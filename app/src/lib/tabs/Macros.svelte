<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import { api, errMsg, type Macro, type MacroEvent } from '../api';
  import { fromEventCode, labelOf } from '../hid';
  import Kbd from '../Kbd.svelte';
  import AsyncButton from '../AsyncButton.svelte';
  import { tr } from '../i18n.svelte';

  let { notify }: { notify: (m: string) => void } = $props();

  const NAME_MAX = 30;
  const BYTES_MAX = 4096;

  let macros = $state<Macro[]>([]);
  let cur = $state(-1);
  let recording = $state(false);
  let loading = $state(true);
  let confirmDel = $state(false);
  let last = 0;

  const active = $derived(cur >= 0 ? macros[cur] : null);

  // Size as the firmware counts it: header 4 bytes per macro, name, 4 bytes per event.
  const bytes = $derived(
    macros.reduce((n, m) => n + 4 + 1 + new TextEncoder().encode(m.name).length * 2 + m.events.length * 4, 0),
  );

  $effect(() => {
    void cur;
    confirmDel = false;
  });

  // A take belongs to one macro: switching, adding or deleting macros ends it (events kept).
  // Derived count: `macros = [...macros]` on every recorded key must not end the take.
  const macroCount = $derived(macros.length);
  $effect(() => {
    void cur;
    void macroCount;
    untrack(endTake); // endTake reads `macros`; tracking it would end the take on every recorded key
  });

  onMount(async () => {
    try {
      macros = await api.listMacros();
      if (macros.length) cur = 0;
    } catch (e) {
      notify(errMsg(e));
    } finally {
      loading = false;
    }
  });

  function newMacro() {
    macros = [...macros, { name: `${tr('Macro', 'Макрос')} ${macros.length + 1}`, events: [] }];
    cur = macros.length - 1;
  }

  function remove() {
    if (cur < 0) return;
    macros = macros.filter((_, i) => i !== cur);
    cur = Math.min(cur, macros.length - 1);
    confirmDel = false;
  }

  function rename(v: string) {
    if (!active) return;
    active.name = v.slice(0, NAME_MAX);
  }

  // Esc restores `before`; bound to the macro the take started on. `held`: usages pressed and not yet released.
  let take: { macro: Macro; before: MacroEvent[]; held: Set<number> } | null = null;

  // Ends the take keeping its events. Keys still held get a release, so the firmware never sees an unmatched press.
  function endTake() {
    recording = false;
    if (!take) return;
    for (const usage of take.held) take.macro.events.push({ usage, down: false, delay_ms: 0 });
    take = null;
    macros = [...macros];
  }

  function onkey(e: KeyboardEvent, down: boolean) {
    if (!recording || !active || !take || take.macro !== active) return;
    e.preventDefault();
    // Esc cancels: restores the events from before this take.
    if (down && e.code === 'Escape') {
      recording = false;
      active.events = take.before;
      take = null;
      macros = [...macros];
      return;
    }
    const k = fromEventCode(e.code);
    if (!k || (e.repeat && down)) return;
    // Releases of keys pressed before the take started are not recorded.
    if (!down && !take.held.has(k.usage)) return;
    if (down) take.held.add(k.usage);
    else take.held.delete(k.usage);
    const now = performance.now();
    const delay = last ? Math.round(now - last) : 0;
    last = now;
    active.events.push({ usage: k.usage, down, delay_ms: delay });
    macros = [...macros];
  }

  function startRec() {
    if (!active) return;
    last = 0;
    take = { macro: active, before: $state.snapshot(active.events), held: new Set() };
    recording = true;
  }

  function move(i: number, d: number) {
    if (!active) return;
    const j = i + d;
    if (j < 0 || j >= active.events.length) return;
    [active.events[i], active.events[j]] = [active.events[j], active.events[i]];
    macros = [...macros];
  }

  function editEv(i: number, patch: Partial<MacroEvent>) {
    if (!active) return;
    Object.assign(active.events[i], patch);
    macros = [...macros];
  }

  function delEv(i: number) {
    if (!active) return;
    active.events.splice(i, 1);
    macros = [...macros];
  }

  async function save() {
    await api.saveMacros(macros);
    notify(tr('Macros salvas no teclado', 'Макросы сохранены на клавиатуре'));
  }
</script>

<div class="workspace" aria-busy={loading}>
  <div class="stage">
    <div class="strip">
      <button onclick={newMacro} disabled={loading}>{tr('Nova macro', 'Новый макрос')}</button>
      <div class="storage">
        <div class="meter" class:over={bytes > BYTES_MAX} style:--v={bytes / BYTES_MAX}></div>
        <span class="num" class:over={bytes > BYTES_MAX}>{bytes} / {BYTES_MAX} bytes</span>
      </div>
      <AsyncButton class="primary" run={save} notify={notify} label={tr('Salvar no teclado', 'Сохранить на клавиатуре')} busyLabel={tr('Salvando…', 'Сохранение…')} disabled={loading} />
    </div>

    <div class="stage-body">
      {#if loading}
        <p class="hint">{tr('Lendo do teclado…', 'Чтение клавиатуры…')}</p>
      {:else if macros.length}
        <div class="narrow list">
          {#each macros as m, i (i)}
            <button aria-pressed={i === cur} onclick={() => (cur = i)}>
              <span class="name">{m.name}</span>
              <span class="hint num">{m.events.length} {tr(m.events.length === 1 ? 'evento' : 'eventos', m.events.length === 1 ? 'событие' : 'событий')}</span>
            </button>
          {/each}
        </div>
      {:else}
        <div class="narrow empty">{tr('Nenhuma macro gravada. Crie uma com “Nova macro”.', 'Макросов пока нет. Создайте его кнопкой «Новый макрос».')}</div>
      {/if}
    </div>
  </div>

  {#if !loading}
    <aside class="inspector">
      {#if active}
        <div class="head">
          <h2>{active.name}</h2>
          {#if confirmDel}
            <span class="hint">{tr(`Excluir “${active.name}”?`, `Удалить «${active.name}»?`)}</span>
            <button class="danger" onclick={remove}>{tr('Sim, excluir', 'Да, удалить')}</button>
            <button onclick={() => (confirmDel = false)}>{tr('Cancelar', 'Отмена')}</button>
          {:else}
            <button class="ghost" onclick={() => (confirmDel = true)}>{tr('Excluir macro', 'Удалить макрос')}</button>
          {/if}
        </div>

        <label class="field">
          <span>{tr('Nome', 'Название')}</span>
          <input value={active.name} maxlength={NAME_MAX} oninput={(e) => rename(e.currentTarget.value)} />
          <output class="num">{active.name.length}/{NAME_MAX}</output>
        </label>

        <div class="record">
          <div class="row">
            <button class:primary={!recording} onclick={startRec} disabled={recording}>{tr('Gravar', 'Запись')}</button>
            <button onclick={endTake} disabled={!recording}>{tr('Parar', 'Остановить')}</button>
            <span class="rec-state" role="status" aria-live="polite">
              {#if recording}<span class="dot rec"></span> {tr('Gravando — Esc cancela', 'Идёт запись — Esc отменяет')}{/if}
            </span>
          </div>
          <input
            placeholder={tr('Foque aqui e pressione teclas', 'Установите фокус сюда и нажимайте клавиши')}
            onkeydown={(e) => onkey(e, true)}
            onkeyup={(e) => onkey(e, false)}
            onblur={endTake}
          />
        </div>

        {#if active.events.length}
          <div class="events">
            <table>
              <thead><tr><th>{tr('Tecla', 'Клавиша')}</th><th>{tr('Ação', 'Действие')}</th><th>{tr('Atraso', 'Задержка')}</th><th></th></tr></thead>
              <tbody>
                {#each active.events as ev, i (i)}
                  <tr>
                    <td><Kbd keys={[labelOf(ev.usage)]} /></td>
                    <td>
                      <button
                        aria-label={ev.down ? tr('Pressionar', 'Нажать') : tr('Soltar', 'Отпустить')}
                        title={ev.down ? tr('Pressionar', 'Нажать') : tr('Soltar', 'Отпустить')}
                        onclick={() => editEv(i, { down: !ev.down })}
                      >{ev.down ? '↓' : '↑'}</button>
                    </td>
                    <td>
                      <input class="num delay" type="number" min="0" aria-label={tr('Atraso (ms)', 'Задержка (мс)')} value={ev.delay_ms} onchange={(e) => editEv(i, { delay_ms: +e.currentTarget.value })} />
                    </td>
                    <td class="acts">
                      <button class="ghost" aria-label={tr('Mover para cima', 'Переместить вверх')} onclick={() => move(i, -1)}>▲</button>
                      <button class="ghost" aria-label={tr('Mover para baixo', 'Переместить вниз')} onclick={() => move(i, 1)}>▼</button>
                      <button class="ghost" aria-label={tr('Remover evento', 'Удалить событие')} onclick={() => delEv(i)}>✕</button>
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {:else}
          <div class="empty">{tr('Clique em Gravar, foque o campo e pressione as teclas.', 'Нажмите «Запись», установите фокус на поле и нажимайте клавиши.')}</div>
        {/if}
      {:else}
        <div class="empty">{tr('Selecione uma macro para editar.', 'Выберите макрос для редактирования.')}</div>
      {/if}
    </aside>
  {/if}
</div>

<style>
  .storage { display: flex; align-items: center; gap: 8px; margin-left: auto; min-width: 0; }
  .meter { width: 120px; }
  .over { color: var(--danger); }
  .list { display: grid; gap: 6px; align-content: start; }
  .list button { display: grid; gap: 2px; width: 100%; text-align: left; }
  .list .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .list .hint { margin: 0; }
  .head { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  .head h2 { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .record { display: grid; gap: 8px; }
  .record input { width: 100%; min-width: 0; }
  .rec-state { display: inline-flex; align-items: center; gap: 6px; }
  .events { overflow-x: auto; }
  table { table-layout: fixed; width: 100%; }
  th, td { padding: 6px 2px; }
  td:first-child { width: 40px; }
  td:nth-child(2) { width: 36px; }
  .delay { width: 50px; padding: 4px 2px; }
  .acts { white-space: nowrap; }
  .acts button { padding: 4px 2px; min-width: 0; }
</style>
