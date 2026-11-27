import { useState } from 'react';
import { Bookmark, Check, Download, Gamepad2, Pencil, Plus, Trash2, Upload } from 'lucide-react';
import { api, pickFiles, pickSavePath } from '../lib/api';
import { useStore, useT } from '../lib/store';
import type { GameProfile, UserPreset } from '../lib/types';
import type { I18nKey } from '../lib/i18n';
import { HotkeyInput, KeyChip, PresetIcon } from '../components/audio';
import { CATEGORY_TONES, PRESET_ICON_CHOICES } from '../lib/presetMeta';
import {
  Button,
  Card,
  Empty,
  IconButton,
  Modal,
  PageHeader,
  PromptDialog,
  TextInput,
} from '../components/ui';
import { cx } from '../lib/cx';
import { usePresetInfo } from '../lib/presetInfo';

const PRESET_FILE = [{ name: 'Voice Studio presets', extensions: ['vspreset', 'json'] }];
const PROFILE_FILE = [{ name: 'Voice Studio profile', extensions: ['vsprofile', 'json'] }];

function EditPreset({ preset, onClose }: { preset: UserPreset; onClose: () => void }) {
  const t = useT();
  const reportError = useStore((s) => s.reportError);
  const hotkeys = useStore((s) => s.settings!.hotkeys);
  const setHotkeys = useStore((s) => s.setHotkeys);
  const ref = `user:${preset.id}`;
  const [name, setName] = useState(preset.name);
  const [icon, setIcon] = useState(preset.icon);
  const [hotkey, setHotkey] = useState<string | null>(hotkeys.presets[ref] ?? null);
  const save = async () => {
    try {
      const p = await api.updateUserPreset({ ...preset, name: name.trim(), icon });
      const s = useStore.getState();
      useStore.setState({ userPresets: s.userPresets.map((x) => (x.id === p.id ? p : x)) });
      const presets = { ...hotkeys.presets };
      if (hotkey) presets[ref] = hotkey;
      else delete presets[ref];
      if (JSON.stringify(presets) !== JSON.stringify(hotkeys.presets))
        await setHotkeys({ ...hotkeys, presets });
      onClose();
    } catch (e) {
      reportError(e);
    }
  };
  return (
    <Modal
      open
      onClose={onClose}
      title={t('common.edit')}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t('common.cancel')}
          </Button>
          <Button variant="primary" onClick={save} disabled={!name.trim()}>
            {t('common.save')}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-5">
        <TextInput label={t('presets.presetName')} value={name} onChange={setName} />
        <div className="flex flex-wrap gap-2">
          {PRESET_ICON_CHOICES.map((i) => (
            <button
              key={i}
              type="button"
              onClick={() => setIcon(i)}
              className={cx(
                'flex size-10 items-center justify-center rounded-xl border transition-colors',
                icon === i
                  ? 'border-brand-400/60 bg-brand-500/20 text-white'
                  : 'border-white/[0.08] text-ink-300 hover:text-white',
              )}
            >
              <PresetIcon name={i} className="size-5" />
            </button>
          ))}
        </div>
        <div>
          <div className="mb-2 text-[13px] font-medium text-ink-200">{t('presets.hotkey')}</div>
          <HotkeyInput value={hotkey} onChange={setHotkey} />
        </div>
      </div>
    </Modal>
  );
}

export default function Presets() {
  const t = useT();
  const users = useStore((s) => s.userPresets);
  const builtinProfiles = useStore((s) => s.builtinProfiles);
  const profiles = useStore((s) => s.profiles);
  const settings = useStore((s) => s.settings!);
  const applyPreset = useStore((s) => s.applyPreset);
  const reportError = useStore((s) => s.reportError);
  const toast = useStore((s) => s.toast);
  const info = usePresetInfo();
  const [editing, setEditing] = useState<UserPreset | null>(null);
  const [savingProfile, setSavingProfile] = useState(false);

  const exportPresets = async (ids: string[] | null, name: string) => {
    const path = await pickSavePath(`${name}.vspreset`, PRESET_FILE);
    if (!path) return;
    try {
      await api.exportPresets(path, ids);
      toast('success', t('toast.exported'));
    } catch (e) {
      reportError(e);
    }
  };
  const importPresets = async () => {
    const [path] = await pickFiles(PRESET_FILE, false);
    if (!path) return;
    try {
      const added = await api.importPresets(path);
      useStore.setState({ userPresets: [...useStore.getState().userPresets, ...added] });
      toast('success', t('toast.imported'));
    } catch (e) {
      reportError(e);
    }
  };
  const deletePreset = async (p: UserPreset) => {
    if (!window.confirm(t('common.confirmDelete', { name: p.name }))) return;
    try {
      await api.deleteUserPreset(p.id);
      const s = useStore.getState();
      useStore.setState({ userPresets: s.userPresets.filter((x) => x.id !== p.id) });
      if (s.settings?.voice.activePreset === `user:${p.id}`)
        useStore.setState({ settings: { ...s.settings, voice: (await api.bootstrap()).settings.voice } });
    } catch (e) {
      reportError(e);
    }
  };

  const saveProfile = async (name: string) => {
    try {
      const p = await api.saveProfile(name, 'gamepad');
      const s = useStore.getState();
      useStore.setState({ profiles: [...s.profiles, p], settings: { ...s.settings!, activeProfile: p.id } });
      toast('success', t('toast.saved'));
    } catch (e) {
      reportError(e);
    }
  };
  const applyProfile = async (id: string) => {
    try {
      useStore.getState().replaceSettings(await api.applyProfile(id));
      toast('success', t('toast.profileApplied'));
    } catch (e) {
      reportError(e);
    }
  };
  const exportProfile = async (p: GameProfile, name: string) => {
    const path = await pickSavePath(`${name}.vsprofile`, PROFILE_FILE);
    if (!path) return;
    try {
      await api.exportProfile(p.id, path);
      toast('success', t('toast.exported'));
    } catch (e) {
      reportError(e);
    }
  };
  const importProfile = async () => {
    const [path] = await pickFiles(PROFILE_FILE, false);
    if (!path) return;
    try {
      const p = await api.importProfile(path);
      useStore.setState({ profiles: [...useStore.getState().profiles, p] });
      toast('success', t('toast.imported'));
    } catch (e) {
      reportError(e);
    }
  };
  const deleteProfile = async (p: GameProfile) => {
    if (!window.confirm(t('common.confirmDelete', { name: p.name }))) return;
    try {
      await api.deleteProfile(p.id);
      useStore.setState({ profiles: useStore.getState().profiles.filter((x) => x.id !== p.id) });
    } catch (e) {
      reportError(e);
    }
  };

  const profileName = (p: GameProfile) =>
    p.id.startsWith('builtin:') ? t(`profile.${p.id}` as I18nKey) : p.name;
  const profileDesc = (p: GameProfile) =>
    p.id.startsWith('builtin:')
      ? t(`profileDesc.${p.id}` as I18nKey)
      : `${t(`noise.${p.mic.noise.mode}` as I18nKey)} · ${info(p.voice.activePreset).name}`;

  const ProfileCard = ({ p }: { p: GameProfile }) => {
    const active = settings.activeProfile === p.id;
    return (
      <div
        className={cx(
          'flex flex-col gap-3 rounded-2xl border p-4 transition-colors',
          active ? 'border-brand-400/50 bg-brand-500/[0.1]' : 'border-white/[0.07] bg-white/[0.025]',
        )}
      >
        <div className="flex items-start gap-3">
          <div className="flex size-11 shrink-0 items-center justify-center rounded-xl bg-gradient-to-br from-indigo-500/30 to-cyan-400/20 ring-1 ring-white/10">
            <PresetIcon name={p.icon} className="size-5 text-white" />
          </div>
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-2 truncate text-sm font-semibold text-white">
              <bdi className="truncate">{profileName(p)}</bdi>
              {active && <Check className="size-4 shrink-0 text-brand-300" />}
            </div>
            <div className="mt-0.5 line-clamp-2 text-xs text-ink-300">{profileDesc(p)}</div>
          </div>
        </div>
        <div className="flex items-center gap-1">
          <Button size="sm" variant={active ? 'subtle' : 'secondary'} onClick={() => applyProfile(p.id)}>
            {t('common.apply')}
          </Button>
          <div className="ms-auto flex gap-1">
            <IconButton label={t('presets.export')} onClick={() => exportProfile(p, profileName(p))}>
              <Download className="size-4" />
            </IconButton>
            {!p.id.startsWith('builtin:') && (
              <IconButton label={t('common.delete')} onClick={() => deleteProfile(p)}>
                <Trash2 className="size-4" />
              </IconButton>
            )}
          </div>
        </div>
      </div>
    );
  };

  return (
    <div className="mx-auto max-w-[1400px]">
      <PageHeader title={t('presets.title')} subtitle={t('presets.subtitle')} />
      <div className="flex flex-col gap-5">
        <Card
          title={t('presets.voices')}
          icon={<Bookmark className="size-4" />}
          actions={
            <>
              <Button size="sm" variant="ghost" icon={<Upload className="size-4" />} onClick={importPresets}>
                {t('presets.import')}
              </Button>
              <Button
                size="sm"
                variant="secondary"
                icon={<Download className="size-4" />}
                disabled={!users.length}
                onClick={() => exportPresets(null, 'voice-studio-presets')}
              >
                {t('presets.exportAll')}
              </Button>
            </>
          }
        >
          {users.length === 0 ? (
            <Empty
              icon={<Bookmark className="size-6" />}
              title={t('presets.voices')}
              hint={t('presets.noVoices')}
            />
          ) : (
            <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-3">
              {users.map((p) => {
                const ref = `user:${p.id}`;
                const active = settings.voice.activePreset === ref;
                const hk = settings.hotkeys.presets[ref];
                return (
                  <div
                    key={p.id}
                    className={cx(
                      'flex items-center gap-3 rounded-2xl border p-3.5',
                      active
                        ? 'border-brand-400/50 bg-brand-500/[0.1]'
                        : 'border-white/[0.07] bg-white/[0.025]',
                    )}
                  >
                    <button
                      type="button"
                      onClick={() => applyPreset(ref)}
                      className={cx(
                        'flex size-12 shrink-0 items-center justify-center rounded-xl bg-gradient-to-br ring-1 ring-white/10',
                        CATEGORY_TONES.mine,
                      )}
                    >
                      <PresetIcon name={p.icon} className="size-6 text-white" />
                    </button>
                    <div className="min-w-0 flex-1">
                      <div className="truncate text-sm font-semibold text-white">
                        <bdi>{p.name}</bdi>
                      </div>
                      <div className="flex items-center gap-2 truncate text-[11px] text-ink-300">
                        {info(ref).desc}
                        <KeyChip acc={hk} />
                      </div>
                    </div>
                    <div className="flex gap-1">
                      {!active && (
                        <Button size="sm" variant="secondary" onClick={() => applyPreset(ref)}>
                          {t('common.apply')}
                        </Button>
                      )}
                      <IconButton label={t('common.edit')} onClick={() => setEditing(p)}>
                        <Pencil className="size-4" />
                      </IconButton>
                      <IconButton label={t('presets.export')} onClick={() => exportPresets([p.id], p.name)}>
                        <Download className="size-4" />
                      </IconButton>
                      <IconButton label={t('common.delete')} onClick={() => deletePreset(p)}>
                        <Trash2 className="size-4" />
                      </IconButton>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </Card>

        <Card
          title={t('presets.profiles')}
          subtitle={t('presets.profilesHint')}
          icon={<Gamepad2 className="size-4" />}
          actions={
            <>
              <Button size="sm" variant="ghost" icon={<Upload className="size-4" />} onClick={importProfile}>
                {t('presets.importProfile')}
              </Button>
              <Button
                size="sm"
                variant="primary"
                icon={<Plus className="size-4" />}
                onClick={() => setSavingProfile(true)}
              >
                {t('presets.saveProfile')}
              </Button>
            </>
          }
        >
          <h4 className="mb-3 text-xs font-semibold text-ink-300">{t('presets.builtin')}</h4>
          <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-4">
            {builtinProfiles.map((p) => (
              <ProfileCard key={p.id} p={p} />
            ))}
          </div>
          <h4 className="mt-6 mb-3 text-xs font-semibold text-ink-300">{t('presets.mine')}</h4>
          {profiles.length === 0 ? (
            <p className="text-sm text-ink-400">{t('presets.noProfiles')}</p>
          ) : (
            <div className="grid grid-cols-1 gap-3 md:grid-cols-2 xl:grid-cols-4">
              {profiles.map((p) => (
                <ProfileCard key={p.id} p={p} />
              ))}
            </div>
          )}
        </Card>
      </div>
      {editing && <EditPreset preset={editing} onClose={() => setEditing(null)} />}
      <PromptDialog
        open={savingProfile}
        title={t('presets.saveProfile')}
        label={t('presets.profileName')}
        confirm={t('common.save')}
        cancel={t('common.cancel')}
        onSubmit={saveProfile}
        onClose={() => setSavingProfile(false)}
      />
    </div>
  );
}
