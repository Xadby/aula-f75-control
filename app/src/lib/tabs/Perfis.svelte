<script lang="ts">
  import { onMount } from 'svelte';
  import { open, save } from '@tauri-apps/plugin-dialog';
  import { api, errMsg } from '../api';
  import AsyncButton from '../AsyncButton.svelte';
  import { tr } from '../i18n.svelte';

  let { notify }: { notify: (m: string) => void } = $props();

  let profiles = $state<string[]>([]);
  let newName = $state('');

  const jsonFilter = () => [{ name: tr('Perfil OpenF75', 'Профиль OpenF75'), extensions: ['json'] }];

  async function refresh() {
    profiles = await api.listProfiles();
  }

  onMount(() => refresh().catch((e) => notify(errMsg(e))));

  // Throws on failure so AsyncButton can show it; the list is refreshed after every write.
  async function write(fn: () => Promise<unknown>, ok: string) {
    await fn();
    await refresh();
    if (ok) notify(ok);
  }

  async function run(fn: () => Promise<unknown>, ok: string) {
    try {
      await write(fn, ok);
    } catch (e) {
      notify(errMsg(e));
    }
  }

  async function saveCurrent() {
    await write(() => api.saveProfile(newName.trim()), tr('Perfil salvo', 'Профиль сохранён'));
    newName = '';
  }
  const apply = (name: string) => write(() => api.applyProfile(name), tr('Perfil aplicado', 'Профиль применён'));
  const remove = (name: string) => write(() => api.deleteProfile(name), tr('Perfil excluído', 'Профиль удалён'));
  const backup = () =>
    write(async () => {
      const path = await api.backupNow();
      notify(tr(`Backup em ${path}`, `Резервная копия: ${path}`));
    }, '');
  const restore = async () => {
    const path = await open({ filters: jsonFilter(), multiple: false });
    if (typeof path !== 'string') return;
    await run(() => api.restoreBackup(path), tr('Backup restaurado', 'Резервная копия восстановлена'));
  };

  async function exportOne(name: string) {
    const path = await save({ defaultPath: `${name}.json`, filters: jsonFilter() });
    if (!path) return;
    await run(() => api.exportProfile(name, path), tr('Perfil exportado', 'Профиль экспортирован'));
  }

  async function importOne() {
    const path = await open({ filters: jsonFilter(), multiple: false });
    if (typeof path !== 'string') return;
    await run(() => api.importProfile(path), tr('Perfil importado', 'Профиль импортирован'));
  }
</script>

<div class="workspace">
  <div class="stage">
    <div class="stage-body">
      <div class="stack narrow">
        <div>
          <p class="label">{tr('Perfis salvos', 'Сохранённые профили')}</p>
          {#if profiles.length}
            {#each profiles as p (p)}
              <div class="profile">
                <span class="profile-name">{p}</span>
                <div class="row">
                  <AsyncButton run={() => apply(p)} notify={notify} label={tr('Aplicar', 'Применить')} busyLabel={tr('Aplicando…', 'Применение…')} />
                  <button class="ghost" onclick={() => exportOne(p)}>{tr('Exportar', 'Экспорт')}</button>
                  <AsyncButton class="ghost" run={() => remove(p)} notify={notify} label={tr('Excluir', 'Удалить')} busyLabel={tr('Excluindo…', 'Удаление…')} />
                </div>
              </div>
            {/each}
          {:else}
            <p class="empty">{tr('Nenhum perfil salvo ainda. Salve a configuração atual ou importe um arquivo.', 'Профилей пока нет. Сохраните текущие настройки или импортируйте файл.')}</p>
          {/if}
        </div>

        <div>
          <p class="label">{tr('Novo perfil', 'Новый профиль')}</p>
          <div class="setting">
            <h3>{tr('Salvar configuração atual', 'Сохранить текущие настройки')}</h3>
            <div class="row">
              <input aria-label={tr('Nome do novo perfil', 'Название нового профиля')} placeholder={tr('Nome do novo perfil', 'Название нового профиля')} bind:value={newName} />
              <AsyncButton class="primary" run={saveCurrent} notify={notify} label={tr('Salvar', 'Сохранить')} busyLabel={tr('Salvando…', 'Сохранение…')} disabled={!newName.trim()} />
            </div>
            <p class="hint">{tr('Grava o estado atual do teclado como um perfil com este nome.', 'Сохраняет текущие настройки клавиатуры в профиль с этим названием.')}</p>
          </div>
          <div class="setting">
            <h3>{tr('Importar perfil', 'Импортировать профиль')}</h3>
            <button onclick={importOne}>{tr('Importar perfil…', 'Импортировать профиль…')}</button>
            <p class="hint">{tr('Carrega um arquivo de perfil exportado anteriormente.', 'Загружает ранее экспортированный файл профиля.')}</p>
          </div>
        </div>

        <div>
          <p class="label">{tr('Backup', 'Резервная копия')}</p>
          <div class="setting">
            <h3>{tr('Fazer backup agora', 'Создать резервную копию')}</h3>
            <AsyncButton run={backup} notify={notify} label={tr('Fazer backup agora', 'Создать резервную копию')} busyLabel={tr('Fazendo backup…', 'Создание копии…')} />
            <p class="hint">{tr('Um backup automático é criado na primeira conexão. Este botão cria um backup manual.', 'Автоматическая копия создаётся при первом подключении. Эта кнопка создаёт копию вручную.')}</p>
          </div>
          <div class="setting">
            <h3>{tr('Restaurar backup', 'Восстановить резервную копию')}</h3>
            <button onclick={restore}>{tr('Restaurar backup…', 'Восстановить резервную копию…')}</button>
            <p class="hint">{tr('Restaura as configurações a partir de um arquivo de backup. Antes disso, o estado atual é salvo em uma nova cópia.', 'Восстанавливает настройки из резервной копии. Перед этим текущее состояние сохраняется в новую копию.')}</p>
          </div>
        </div>
      </div>
    </div>
  </div>
</div>

<style>
  .profile {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px 0;
    border-bottom: 1px solid var(--line);
  }
  .profile-name {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row input { flex: 1; min-width: 160px; }
</style>
