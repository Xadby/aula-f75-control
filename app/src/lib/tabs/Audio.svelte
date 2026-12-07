<script lang="ts">
  import { onDestroy } from 'svelte';
  import { api, errMsg } from '../api';
  import Slider from '../Slider.svelte';
  import { isMac } from '../platform';
  import { tr } from '../i18n.svelte';

  let { notify, busy = $bindable(false) }: { notify: (m: string) => void; busy?: boolean } = $props();

  let gain = $state(1.5);
  let running = $state(false);

  async function start() {
    try {
      await api.audioStart(gain);
      running = true;
      busy = true;
      notify(tr('Áudio iniciado', 'Аудио запущено'));
    } catch (e) {
      notify(errMsg(e));
    }
  }

  async function stop() {
    try {
      await api.audioStop();
      notify(tr('Áudio parado', 'Аудио остановлено'));
    } catch (e) {
      notify(errMsg(e));
    } finally {
      running = false;
      busy = false;
    }
  }

  onDestroy(() => {
    if (running) api.audioStop().catch(() => {});
  });
</script>

<div class="workspace">
  <div class="stage">
    <div class="stage-body">
      <div class="stack narrow">
        <div class="setting">
          <h3>{tr('Ganho', 'Усиление')}</h3>
          <Slider id="ganho" label={tr('Multiplicador', 'Множитель')} bind:value={gain} min={0.5} max={4} step={0.1} digits={1} disabled={running} format={(v) => `${v.toFixed(1).replace('.', ',')}×`} />
          <p class="hint">{tr('Multiplica o áudio captado antes da reação (0.5 a 4).', 'Умножает уровень входящего звука перед реакцией подсветки (от 0,5 до 4).')}</p>
        </div>
        <div class="setting">
          <h3>{tr('Entrada', 'Вход')}</h3>
          <span class="hint">{isMac ? tr('Dispositivo de loopback', 'Устройство loopback') : tr('Loopback do sistema', 'Системный loopback')}</span>
          <p class="hint">{isMac ? tr('No macOS, o som do sistema precisa passar por um dispositivo de loopback, como o BlackHole. ', 'В macOS системный звук нужно направить через loopback-устройство, например BlackHole. ') : tr('Reage ao som do sistema (loopback). ', 'Реагирует на системный звук (loopback). ')}{tr('No receptor 2.4G a taxa cai para cerca de 3 fps: prefira o cabo.', 'С приёмником 2,4 ГГц частота снижается примерно до 3 кадров/с; рекомендуется подключить кабель.')}</p>
        </div>
        <div class="stack">
          {#if running}
            <button class="danger wide" onclick={stop}>{tr('Parar', 'Остановить')}</button>
            <p class="hint"><span class="dot rec"></span> {tr('Reagindo ao áudio. Enquanto roda, as outras gravações ficam desativadas.', 'Реагирует на звук. Пока функция работает, другие операции записи отключены.')}</p>
          {:else}
            <button class="primary wide" onclick={start}>{tr('Iniciar', 'Запустить')}</button>
            <p class="hint"><span class="dot"></span> {tr('Parado', 'Остановлено')}</p>
          {/if}
        </div>
      </div>
    </div>
  </div>
</div>

<style>
  .wide {
    width: 100%;
  }
</style>
