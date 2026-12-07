<script lang="ts">
  import { onMount } from 'svelte';
  import { api, errMsg } from '../api';
  import AsyncButton from '../AsyncButton.svelte';
  import Slider from '../Slider.svelte';
  import { tr } from '../i18n.svelte';

  let {
    notify,
    kind,
  }: { notify: (m: string) => void; kind: 'cable' | 'dongle' | null } = $props();

  // UI seconds → label; "" = never. Values match SLEEP_TABLE in the lib.
  const SLEEP: [string, string, number | null][] = [
    ['Nunca', 'Никогда', null],
    ['1 min', '1 мин', 60],
    ['1,5 min', '1,5 мин', 90],
    ['2 min', '2 мин', 120],
    ['3 min', '3 мин', 180],
    ['4 min', '4 мин', 240],
    ['5 min', '5 мин', 300],
    ['10 min', '10 мин', 600],
    ['15 min', '15 мин', 900],
    ['20 min', '20 мин', 1200],
  ];

  let sleep = $state<number | null>(null);
  let debounce = $state(1);
  let knobVolume = $state<boolean | null>(null);
  let confirmReset = $state(false);
  let loading = $state(true);

  onMount(async () => {
    try {
      const [secs, deb, knob] = await api.getPower();
      sleep = secs;
      debounce = deb;
      knobVolume = knob;
    } catch (e) {
      notify(errMsg(e));
    } finally {
      loading = false;
    }
  });

  async function setSleep(v: number | null) {
    sleep = v;
    try {
      await api.setSleep(v);
      notify(tr('Suspensão gravada', 'Тайм-аут сна сохранён'));
    } catch (e) {
      notify(errMsg(e));
    }
  }

  async function setDebounce(v: number) {
    debounce = v;
    try {
      await api.setDebounce(v);
      notify(tr('Debounce gravado', 'Параметр debounce сохранён'));
    } catch (e) {
      notify(errMsg(e));
    }
  }

  async function setKnob(v: boolean) {
    const prev = knobVolume;
    knobVolume = v;
    try {
      await api.setKnob(v);
      notify(v ? tr('Rodinha controla o volume', 'Колесо управляет громкостью') : tr('Rodinha controla a iluminação', 'Колесо управляет подсветкой'));
    } catch (e) {
      knobVolume = prev;
      notify(errMsg(e));
    }
  }

  async function reset() {
    await api.factoryReset();
    confirmReset = false;
    notify(tr('Comando de reset enviado; confirme o estado no teclado', 'Команда сброса отправлена; проверьте состояние клавиатуры'));
  }
</script>

<div class="workspace">
  <div class="stage">
    <div class="stage-body">
      <div class="stack narrow">
        <div class="setting">
          <h3>{tr('Suspensão automática', 'Автоматический сон')}</h3>
          <select
            aria-label={tr('Suspensão automática', 'Автоматический сон')}
            disabled={loading}
            value={sleep ?? ''}
            onchange={(e) => setSleep(e.currentTarget.value === '' ? null : +e.currentTarget.value)}
          >
            {#each SLEEP as [portuguese, russian, secs] (secs)}
              <option value={secs ?? ''}>{tr(portuguese, russian)}</option>
            {/each}
          </select>
          <p class="hint">{tr('Vale só no modo sem fio (receptor 2.4G). No cabo o teclado não dorme.', 'Работает только в беспроводном режиме (приёмник 2,4 ГГц). По кабелю клавиатура не переходит в сон.')}</p>
        </div>

        <div class="setting">
          <h3>Debounce</h3>
          <Slider id="atraso" label={tr('Atraso', 'Задержка')} value={debounce} min={0} max={4} disabled={loading} format={(v) => tr(`Nível ${v} de 4`, `Уровень ${v} из 4`)} onchange={setDebounce} />
          <p class="hint">{tr('Atraso antirrebote das teclas. Valores de 0 a 4.', 'Защита от дребезга клавиш. Значения от 0 до 4.')}</p>
        </div>

        <div class="setting">
          <h3>{tr('Rodinha', 'Колесо')}</h3>
          <div class="seg" role="group" aria-label={tr('Função da rodinha', 'Функция колеса')}>
            <button aria-pressed={knobVolume === true} disabled={loading || kind !== 'dongle'} onclick={() => setKnob(true)}>{tr('Volume', 'Громкость')}</button>
            <button aria-pressed={knobVolume === false} disabled={loading || kind !== 'dongle'} onclick={() => setKnob(false)}>{tr('Iluminação', 'Подсветка')}</button>
          </div>
          <p class="hint">{tr(
            'Volume: girar muda o volume e apertar silencia. Iluminação: girar muda o brilho e apertar troca o efeito. No teclado, segurar a rodinha por 3 s também alterna. A configuração só foi confirmada no receptor 2.4G; no cabo, os controles ficam desativados.',
            'Громкость: поворот меняет громкость, нажатие отключает звук. Подсветка: поворот меняет яркость, нажатие переключает эффект. Удержание колеса 3 секунды также переключает режим. Настройка подтверждена только с приёмником 2,4 ГГц; по кабелю элементы управления отключены.',
          )}</p>
        </div>

        <div class="card danger">
          <h3>{tr('Restaurar de fábrica', 'Сбросить настройки')}</h3>
          <p class="hint">{tr('Apaga as configurações gravadas no teclado. Um backup do estado atual será salvo antes do comando.', 'Удаляет настройки, сохранённые в клавиатуре. Перед сбросом будет создана резервная копия текущего состояния.')}</p>
          {#if confirmReset}
            <p>{tr('Tem certeza?', 'Вы уверены?')}</p>
            <div class="row">
              <AsyncButton class="danger" run={reset} notify={notify} label={tr('Sim, restaurar', 'Да, сбросить')} busyLabel={tr('Restaurando…', 'Сброс…')} />
              <button onclick={() => (confirmReset = false)}>{tr('Cancelar', 'Отмена')}</button>
            </div>
          {:else}
            <div class="row">
              <button class="danger" onclick={() => (confirmReset = true)}>{tr('Restaurar de fábrica', 'Сбросить настройки')}</button>
            </div>
          {/if}
        </div>
      </div>
    </div>
  </div>
</div>
