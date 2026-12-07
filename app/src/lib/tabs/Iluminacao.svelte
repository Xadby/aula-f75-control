<script lang="ts">
  import { onMount } from 'svelte';
  import Keyboard from '../Keyboard.svelte';
  import Slider from '../Slider.svelte';
  import AsyncButton from '../AsyncButton.svelte';
  import EffectThumb from '../EffectThumb.svelte';
  import { isReactive, makeFx, type RGB } from '../fx';
  import { api, hex, unhex, errMsg, type Effect, type Key, type Lighting, type Colour } from '../api';
  import { tr } from '../i18n.svelte';

  let { notify }: { notify: (m: string) => void } = $props();

  let keys = $state<Key[]>([]);
  let effects = $state<Effect[]>([]);
  let light = $state<Lighting | null>(null);
  let row = $state(0);
  let brightness = $state(9);
  let speed = $state(2);
  let mode = $state<'slot' | 'custom' | 'random'>('slot');
  let slot = $state(0);
  let custom = $state('#ff0000');
  let loading = $state(true);
  let hover = $state(-1); // gallery card whose preview animates

  const cur = $derived(effects[row]);
  const noOptions = $derived(!cur?.brightness && !cur?.speed && !cur?.colour);
  const effectLabel = (name: string) => {
    const labels: Record<string, string> = {
      'Fixed on': 'Постоянный свет',
      Respire: 'Дыхание',
      Rainbow: 'Радуга',
      'Flash away': 'Вспышка',
      Raindrops: 'Капли дождя',
      'Rainbow wheel': 'Радужное колесо',
      'Ripples shining': 'Светящиеся волны',
      'Stars twinkle': 'Мерцание звёзд',
      'Shadow disappear': 'Исчезающая тень',
      'Retro snake': 'Ретро-змейка',
      'Neon stream': 'Неоновый поток',
      Reaction: 'Реакция',
      'Sine wave': 'Синусоидальная волна',
      'Retinue scanning': 'Скользящий поток',
      'Rotating windmill': 'Вращающаяся мельница',
      'Colorful waterfall': 'Цветной водопад',
      Blossoming: 'Цветение',
      'Rotating storm': 'Вращающийся шторм',
      'Self-define': 'Пользовательский режим',
      Off: 'Выкл.',
    };
    return tr(name, labels[name] ?? name);
  };

  const unit = (c: [number, number, number]): RGB => [c[0] / 255, c[1] / 255, c[2] / 255];

  // Animated simulation of the chosen settings. Rebuilt on every change; LEDs stay off until the keyboard is read.
  const fx = $derived.by(() => {
    if (!cur || loading) return undefined;
    const fixed = mode === 'custom' ? unhex(custom) : (light?.palette[row]?.[slot] ?? [255, 255, 255]);
    return makeFx({
      name: cur.name,
      colour: !cur.colour || mode === 'random' ? null : unit(fixed),
      speed: cur.speed ? speed : 2,
      brightness: cur.brightness ? brightness : 9,
      perkey: light?.perkey.map(unit),
    });
  });

  onMount(async () => {
    try {
      [keys, effects] = await Promise.all([api.layout(), api.effects()]);
      light = await api.readLighting();
      if (light.row !== null) row = light.row;
      const s = light.slots[row];
      if (s) {
        brightness = s[0];
        speed = s[1];
        // Colour nibble: 0-6 palette slot, 7 random (Device::apply_effect).
        if (s[2] === 7) mode = 'random';
        else if (s[2] <= 6) slot = s[2];
      }
    } catch (e) {
      notify(errMsg(e));
    } finally {
      loading = false;
    }
  });

  async function apply() {
    // Snapshot: the controls stay editable during the HID write.
    const r = row, b = brightness, s = speed, m = mode, sl = slot, rgb = unhex(custom);
    const colour: Colour = m === 'random' ? 'random' : m === 'custom' ? { custom: rgb } : { slot: sl };
    await api.applyEffect(r, b, s, colour);
    // No re-read: the receiver often misses the per-key read (0x42) right after a write.
    if (light) {
      light.row = r;
      const curSlot = light.slots[r]?.[2] ?? 0;
      const nibble = m === 'random' ? 7 : m === 'slot' ? sl : curSlot === 7 ? 0 : curSlot;
      light.slots[r] = [b, s, nibble];
      if (m === 'custom') light.palette[r][nibble] = rgb;
    }
    notify(tr('Efeito aplicado', 'Эффект применён'));
  }
</script>

<div class="workspace" aria-busy={loading}>
  <div class="stage">
    <div class="stage-body">
      <!-- The model shows while the keyboard is read; LEDs light up once the reading arrives. -->
      <Keyboard {keys} labelOf={(k) => k.name} {fx} />
      {#if loading}
        <p class="hint">{tr('Lendo do teclado…', 'Чтение клавиатуры…')}</p>
        <div class="gallery" aria-hidden="true">
          {#each Array(6) as _}<span class="skeleton tile"></span>{/each}
        </div>
      {:else}
        <div class="gallery" role="group" aria-label={tr('Efeito', 'Эффект')}>
          {#each effects as e, i (e.row)}
            <button
              aria-pressed={row === i}
              onclick={() => (row = i)}
              onpointerenter={() => (hover = i)}
              onpointerleave={() => hover === i && (hover = -1)}>
              <EffectThumb name={e.name} live={hover === i} />
              <span class="meta">
                <span class="name">{effectLabel(e.name)}</span>
                <span class="num">{e.row + 1}</span>
              </span>
              {#if isReactive(e.name)}<span class="tag">{tr('Reage à digitação', 'Реагирует на нажатия')}</span>{/if}
            </button>
          {/each}
        </div>
      {/if}
    </div>
  </div>

  <aside class="inspector">
    <div>
      <h2>{cur ? effectLabel(cur.name) : ''}</h2>
      <p class="hint">{tr(`Efeito ${row + 1}`, `Эффект ${row + 1}`)}</p>
      {#if cur && isReactive(cur.name)}
        <p class="hint">{tr(
          'O teclado fica apagado até você pressionar uma tecla: a luz nasce de cada tecla digitada.',
          'Клавиатура не светится, пока вы не нажмёте клавишу: подсветка появляется от каждого нажатия.',
        )}</p>
      {/if}
    </div>

    {#if cur?.brightness}
      <Slider id="brilho" label={tr('Brilho', 'Яркость')} bind:value={brightness} min={0} max={9} format={(v) => tr(`${v} de 9`, `${v} из 9`)} />
    {/if}
    {#if cur?.speed}
      <Slider id="velocidade" label={tr('Velocidade', 'Скорость')} bind:value={speed} min={0} max={4} format={(v) => tr(`${v} de 4`, `${v} из 4`)} />
    {/if}

    {#if cur?.colour}
      <div class="colour">
        <span class="label">{tr('Cor', 'Цвет')}</span>
        <div class="row">
          {#each light?.palette[row] ?? [] as rgb, i (i)}
            <button
              class="swatch"
              aria-pressed={mode === 'slot' && slot === i}
              aria-label={tr(`Cor ${i + 1}`, `Цвет ${i + 1}`)}
              style:background={hex(rgb)}
              onclick={() => ((mode = 'slot'), (slot = i))}
            ></button>
          {/each}
          <input
            class="custom"
            class:sel={mode === 'custom'}
            type="color"
            aria-label={tr('Cor personalizada', 'Свой цвет')}
            bind:value={custom}
            oninput={() => (mode = 'custom')}
          />
        </div>
        <label class="check">
          <input type="checkbox" checked={mode === 'random'} onchange={(e) => (mode = e.currentTarget.checked ? 'random' : 'slot')} />
          {tr('Aleatório', 'Случайный')}
        </label>
      </div>
    {/if}

    {#if noOptions}
      <p class="hint">{tr('Este efeito não tem ajustes.', 'У этого эффекта нет настроек.')}</p>
    {/if}

    <AsyncButton class="primary apply" label={tr('Aplicar', 'Применить')} busyLabel={tr('Aplicando…', 'Применение…')} run={apply} {notify} />
  </aside>
</div>

<style>
  .gallery {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(168px, 1fr));
    gap: 10px;
  }
  .gallery button {
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 8px;
    padding: 8px 8px 10px;
    text-align: left;
    background: var(--panel);
    border-color: var(--line);
    box-shadow: none;
    transition: border-color var(--dur-base) var(--ease-out), transform var(--dur-base) var(--ease-out);
  }
  .gallery button:hover:not(:disabled) { background: var(--panel); border-color: var(--line-strong); transform: translateY(-1px); }
  /* Selected: accent outline instead of the global accent fill, so the preview stays readable. */
  .gallery button[aria-pressed="true"],
  .gallery button[aria-pressed="true"]:hover {
    background: color-mix(in srgb, var(--accent) 8%, var(--panel));
    color: var(--text);
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }
  .meta { display: flex; align-items: baseline; justify-content: space-between; gap: 8px; padding: 0 2px; }
  .gallery .num { color: var(--muted); font: 12px var(--mono); }
  .tile { aspect-ratio: 1760 / 900; }
  .name { overflow-wrap: anywhere; font-weight: 500; }
  .gallery button { position: relative; }
  .tag { position: absolute; top: 12px; right: 12px; padding: 1px 6px; font-size: 11px; color: var(--text); background: color-mix(in srgb, var(--panel) 85%, transparent); border: 1px solid var(--line); border-radius: 999px; }
  .colour { display: grid; gap: 8px; }
  .colour .row { gap: 6px; }
  .custom.sel { outline: 2px solid var(--text); outline-offset: 2px; }
  .check { display: flex; align-items: center; gap: 8px; }
  .inspector :global(button.apply) { width: 100%; }
</style>
