import {
  Cable,
  Download,
  FolderOpen,
  Gauge,
  Info,
  Keyboard,
  RefreshCw,
  Settings2,
  Stethoscope,
  Upload,
  Volume2,
} from 'lucide-react';
import { api, pickFiles, pickSavePath } from '../lib/api';
import { useStore, useT, type SettingsTab } from '../lib/store';
import { findDuplicates } from '../lib/hotkey';
import type { I18nKey } from '../lib/i18n';
import type { DeviceInfo, DeviceRef, HotkeySettings, PerformanceProfile } from '../lib/types';
import { HotkeyInput } from '../components/audio';
import Diagnostics from '../components/Diagnostics';
import { Badge, Button, Card, Collapsible, PageHeader, Segmented, Select, Switch } from '../components/ui';
import { cx } from '../lib/cx';
import { usePresetInfo } from '../lib/presetInfo';

const BACKUP_FILE = [{ name: 'Voice Studio backup', extensions: ['vsbackup', 'json'] }];

function deviceOptions(
  list: DeviceInfo[],
  current: DeviceRef | null,
  first: { value: string; label: string },
  t: (k: I18nKey) => string,
) {
  const opts: { value: string; label: string; badge?: string }[] = [
    first,
    ...list.map((d) => ({
      value: d.id,
      label: d.name,
      badge: d.virtualKind ? 'VB-CABLE' : d.isDefault ? t('common.default') : undefined,
    })),
  ];
  if (current && !list.some((d) => d.id === current.id)) {
    opts.push({ value: current.id, label: `${current.name} (✕)`, badge: undefined });
  }
  return opts;
}

function DevicesTab() {
  const t = useT();
  const devices = useStore((s) => s.devices);
  const a = useStore((s) => s.settings!.audio);
  const patch = useStore((s) => s.patchAudio);
  const refresh = useStore((s) => s.refreshDevices);
  const setWizardOpen = useStore((s) => s.setWizardOpen);
  if (!devices) return null;
  const pick = (list: DeviceInfo[], id: string): DeviceRef | null => {
    if (!id) return null;
    const d = list.find((x) => x.id === id);
    return d ? { id: d.id, name: d.name } : null;
  };
  const outputsSorted = [...devices.outputs].sort(
    (x, y) => Number(!!y.virtualKind) - Number(!!x.virtualKind),
  );
  const physicalInputs = devices.inputs.filter((d) => !d.virtualKind);
  const virtualInputs = devices.inputs.filter((d) => d.virtualKind);
  return (
    <div className="flex flex-col gap-6">
      <div className="flex flex-wrap items-center gap-3">
        <Badge tone={devices.virtualCable.installed ? 'success' : 'warning'}>
          <Cable className="size-3.5" /> VB-CABLE:{' '}
          {devices.virtualCable.installed ? t('diag.installed') : t('diag.notInstalled')}
        </Badge>
        <Badge tone="neutral">
          {t('diag.host')}: <bdi dir="ltr">{devices.host}</bdi>
        </Badge>
        <div className="ms-auto flex gap-2">
          <Button size="sm" variant="ghost" icon={<RefreshCw className="size-4" />} onClick={refresh}>
            {t('common.refresh')}
          </Button>
          <Button size="sm" variant="subtle" onClick={() => setWizardOpen(true)}>
            {t('settings.wizard')}
          </Button>
        </div>
      </div>
      <Select
        label={t('settings.input')}
        value={a.input?.id ?? ''}
        onChange={(id) => patch({ input: pick(devices.inputs, id) })}
        options={deviceOptions(
          [...physicalInputs, ...virtualInputs],
          a.input,
          { value: '', label: t('common.default') },
          t,
        )}
      />
      <Select
        label={t('settings.virtualOutput')}
        value={a.virtualOutput?.id ?? ''}
        onChange={(id) => patch({ virtualOutput: pick(devices.outputs, id) })}
        options={deviceOptions(
          outputsSorted,
          a.virtualOutput,
          { value: '', label: t('settings.noVirtual') },
          t,
        )}
        hint={t('settings.virtualHint')}
      />
      <Select
        label={t('settings.monitorOutput')}
        value={a.monitorOutput?.id ?? ''}
        onChange={(id) => patch({ monitorOutput: pick(devices.outputs, id) })}
        options={deviceOptions(
          devices.outputs.filter((d) => !d.virtualKind),
          a.monitorOutput,
          { value: '', label: t('common.default') },
          t,
        )}
        hint={t('settings.monitorHint')}
      />
      <div>
        <div className="mb-1.5 text-[13px] font-medium text-ink-200">{t('settings.inputChannel')}</div>
        <Segmented
          size="sm"
          value={a.inputChannel}
          onChange={(inputChannel) => patch({ inputChannel })}
          options={(['mix', 'left', 'right'] as const).map((c) => ({
            value: c,
            label: t(`settings.channel.${c}`),
          }))}
        />
      </div>
      <p className="text-xs text-ink-400">{t('settings.restartNote')}</p>
      <div className="flex flex-wrap gap-2">
        <Button
          size="sm"
          variant="ghost"
          icon={<Volume2 className="size-4" />}
          onClick={() => api.openSoundSettings('sound').catch(useStore.getState().reportError)}
        >
          {t('settings.soundSettings')}
        </Button>
        <Button
          size="sm"
          variant="ghost"
          onClick={() => api.openSoundSettings('privacy').catch(useStore.getState().reportError)}
        >
          {t('settings.privacy')}
        </Button>
      </div>
    </div>
  );
}

function PerformanceTab() {
  const t = useT();
  const a = useStore((s) => s.settings!.audio);
  const patch = useStore((s) => s.patchAudio);
  const profiles: PerformanceProfile[] = ['low_latency', 'balanced', 'max_stability'];
  return (
    <div className="flex flex-col gap-4">
      <div className="text-[13px] font-medium text-ink-200">{t('settings.profile')}</div>
      <div className="grid grid-cols-1 gap-3 md:grid-cols-3">
        {profiles.map((p) => (
          <button
            key={p}
            type="button"
            onClick={() => patch({ profile: p })}
            className={cx(
              'rounded-2xl border p-4 text-start transition-colors',
              a.profile === p
                ? 'border-brand-400/60 bg-brand-500/[0.12]'
                : 'border-white/[0.07] bg-white/[0.025] hover:border-white/15',
            )}
          >
            <div className="text-sm font-semibold text-white">{t(`settings.profile.${p}`)}</div>
            <p className="mt-1 text-xs leading-relaxed text-ink-300">{t(`settings.profileDesc.${p}`)}</p>
          </button>
        ))}
      </div>
      <p className="text-xs text-ink-400">{t('settings.restartNote')}</p>
    </div>
  );
}

const HOTKEY_ACTIONS: { key: keyof HotkeySettings; label: I18nKey }[] = [
  { key: 'toggleMute', label: 'settings.hk.toggleMute' },
  { key: 'toggleNoise', label: 'settings.hk.toggleNoise' },
  { key: 'toggleVoice', label: 'settings.hk.toggleVoice' },
  { key: 'nextPreset', label: 'settings.hk.nextPreset' },
  { key: 'prevPreset', label: 'settings.hk.prevPreset' },
  { key: 'stopSounds', label: 'settings.hk.stopSounds' },
];

function HotkeysTab() {
  const t = useT();
  const h = useStore((s) => s.settings!.hotkeys);
  const setHotkeys = useStore((s) => s.setHotkeys);
  const errors = useStore((s) => s.hotkeyErrors);
  const sounds = useStore((s) => s.soundboard.sounds);
  const builtins = useStore((s) => s.builtinPresets);
  const users = useStore((s) => s.userPresets);
  const info = usePresetInfo();
  const all = [
    h.pushToTalk,
    h.toggleMute,
    h.toggleNoise,
    h.toggleVoice,
    h.nextPreset,
    h.prevPreset,
    h.stopSounds,
    ...Object.values(h.presets),
    ...sounds.map((s) => s.hotkey),
  ];
  const dup = findDuplicates(all);
  const set = (patch: Partial<HotkeySettings>) => setHotkeys({ ...h, ...patch });
  const presetRefs = [...builtins.map((b) => `builtin:${b.id}`), ...users.map((u) => `user:${u.id}`)];
  return (
    <div className="flex flex-col gap-5">
      <p className="rounded-xl border border-white/[0.07] bg-white/[0.03] px-4 py-3 text-xs leading-relaxed text-ink-300">
        {t('settings.hk.note')}
      </p>
      {errors.length > 0 && (
        <div className="rounded-xl border border-rose-400/25 bg-rose-500/10 px-4 py-3 text-xs text-rose-100">
          <div className="mb-1 font-semibold">{t('settings.hk.errors')}</div>
          {errors.map((e, i) => (
            <div key={i}>
              <bdi dir="ltr">
                {e.accelerator} — {e.message}
              </bdi>
            </div>
          ))}
        </div>
      )}
      <div className="rounded-2xl border border-white/[0.07] bg-white/[0.02] p-4">
        <Switch
          label={t('settings.hk.pttEnable')}
          description={t('settings.hk.pttHint')}
          checked={h.pushToTalkEnabled}
          onChange={(v) => set({ pushToTalkEnabled: v })}
        />
        <div className="mt-4 flex flex-wrap items-center justify-between gap-3">
          <span className="text-sm text-ink-200">{t('settings.hk.pushToTalk')}</span>
          <HotkeyInput
            value={h.pushToTalk}
            conflict={!!h.pushToTalk && dup.has(h.pushToTalk)}
            onChange={(v) => set({ pushToTalk: v })}
          />
        </div>
      </div>
      <div className="flex flex-col divide-y divide-white/[0.05] rounded-2xl border border-white/[0.07] bg-white/[0.02] px-4">
        {HOTKEY_ACTIONS.map((a) => {
          const value = h[a.key] as string | null;
          return (
            <div key={a.key} className="flex flex-wrap items-center justify-between gap-3 py-3">
              <span className="text-sm text-ink-200">{t(a.label)}</span>
              <HotkeyInput
                value={value}
                conflict={!!value && dup.has(value)}
                onChange={(v) => set({ [a.key]: v } as Partial<HotkeySettings>)}
              />
            </div>
          );
        })}
      </div>
      <Collapsible title={t('nav.voices')} icon={<Keyboard className="size-4" />}>
        <div className="flex flex-col divide-y divide-white/[0.05]">
          {presetRefs.map((ref) => {
            const value = h.presets[ref] ?? null;
            return (
              <div key={ref} className="flex flex-wrap items-center justify-between gap-3 py-2.5">
                <span className="text-sm text-ink-200">
                  <bdi>{info(ref).name}</bdi>
                </span>
                <HotkeyInput
                  value={value}
                  conflict={!!value && dup.has(value)}
                  onChange={(v) => {
                    const presets = { ...h.presets };
                    if (v) presets[ref] = v;
                    else delete presets[ref];
                    set({ presets });
                  }}
                />
              </div>
            );
          })}
        </div>
      </Collapsible>
    </div>
  );
}

function GeneralTab() {
  const t = useT();
  const s = useStore((x) => x.settings!);
  const patch = useStore((x) => x.patchAudio);
  const setLanguage = useStore((x) => x.setLanguage);
  return (
    <div className="flex flex-col gap-5">
      <div>
        <div className="mb-1.5 text-[13px] font-medium text-ink-200">{t('settings.language')}</div>
        <Segmented
          value={s.language}
          onChange={setLanguage}
          options={[
            { value: 'ar', label: 'العربية' },
            { value: 'en', label: 'English' },
          ]}
        />
      </div>
      <Switch
        label={t('settings.autoStart')}
        checked={s.audio.autoStart}
        onChange={(v) => patch({ autoStart: v })}
      />
      <Switch
        label={t('settings.closeToTray')}
        checked={s.audio.closeToTray}
        onChange={(v) => patch({ closeToTray: v })}
      />
      <Switch
        label={t('settings.feedback')}
        checked={s.audio.feedbackProtection}
        onChange={(v) => patch({ feedbackProtection: v })}
      />
    </div>
  );
}

function BackupTab() {
  const t = useT();
  const toast = useStore((s) => s.toast);
  const reportError = useStore((s) => s.reportError);
  const exportAll = async () => {
    const path = await pickSavePath('voice-studio-backup.vsbackup', BACKUP_FILE);
    if (!path) return;
    try {
      await api.exportAll(path);
      toast('success', t('settings.backup.done'));
    } catch (e) {
      reportError(e);
    }
  };
  const importAll = async () => {
    const [path] = await pickFiles(BACKUP_FILE, false);
    if (!path) return;
    try {
      await api.importAll(path);
      await useStore.getState().init();
      toast('success', t('settings.backup.restored'));
    } catch (e) {
      reportError(e);
    }
  };
  return (
    <div className="flex flex-col gap-4">
      <div className="flex flex-wrap items-center justify-between gap-4 rounded-2xl border border-white/[0.07] bg-white/[0.02] p-4">
        <div>
          <div className="text-sm font-medium text-white">{t('settings.backup.export')}</div>
          <p className="mt-0.5 text-xs text-ink-300">{t('settings.backup.exportDesc')}</p>
        </div>
        <Button variant="secondary" icon={<Download className="size-4" />} onClick={exportAll}>
          {t('common.export')}
        </Button>
      </div>
      <div className="flex flex-wrap items-center justify-between gap-4 rounded-2xl border border-white/[0.07] bg-white/[0.02] p-4">
        <div>
          <div className="text-sm font-medium text-white">{t('settings.backup.import')}</div>
          <p className="mt-0.5 text-xs text-ink-300">{t('settings.backup.importDesc')}</p>
        </div>
        <Button variant="secondary" icon={<Upload className="size-4" />} onClick={importAll}>
          {t('common.import')}
        </Button>
      </div>
      <Button
        variant="ghost"
        className="self-start"
        icon={<FolderOpen className="size-4" />}
        onClick={() => api.openFolder('data').catch(reportError)}
      >
        {t('settings.backup.folder')}
      </Button>
    </div>
  );
}

function AboutTab() {
  const t = useT();
  const app = useStore((s) => s.app);
  return (
    <div className="flex flex-col gap-4 text-sm">
      <div className="flex items-center gap-4">
        <img src="/icon.png" alt="" className="size-14 rounded-2xl" />
        <div>
          <div className="text-lg font-bold text-white">
            <bdi>Voice Studio</bdi>
          </div>
          <div className="text-xs text-ink-300">
            {t('settings.about.version')} <bdi dir="ltr">{app?.version}</bdi> · <bdi dir="ltr">{app?.os}</bdi>
          </div>
        </div>
      </div>
      <div className="rounded-2xl border border-white/[0.07] bg-white/[0.02] p-4">
        <div className="font-medium text-white">{t('settings.about.driver')}</div>
        <p className="mt-1 text-xs leading-relaxed text-ink-300">{t('settings.about.driverText')}</p>
        <Button
          size="sm"
          variant="ghost"
          className="mt-2"
          onClick={() => api.openUrl('https://vb-audio.com/Cable/').catch(useStore.getState().reportError)}
        >
          vb-audio.com/Cable
        </Button>
      </div>
      <div className="rounded-2xl border border-white/[0.07] bg-white/[0.02] p-4">
        <div className="font-medium text-white">{t('settings.about.licenses')}</div>
        <p className="mt-1 text-xs leading-relaxed text-ink-300">{t('settings.about.licensesText')}</p>
      </div>
    </div>
  );
}

const TABS: { id: SettingsTab; icon: React.ReactNode }[] = [
  { id: 'devices', icon: <Cable className="size-4" /> },
  { id: 'performance', icon: <Gauge className="size-4" /> },
  { id: 'hotkeys', icon: <Keyboard className="size-4" /> },
  { id: 'general', icon: <Settings2 className="size-4" /> },
  { id: 'backup', icon: <Download className="size-4" /> },
  { id: 'diagnostics', icon: <Stethoscope className="size-4" /> },
  { id: 'about', icon: <Info className="size-4" /> },
];

export default function Settings() {
  const t = useT();
  const tab = useStore((s) => s.settingsTab);
  const openSettings = useStore((s) => s.openSettings);
  return (
    <div className="mx-auto max-w-[1200px]">
      <PageHeader title={t('settings.title')} subtitle={t('settings.subtitle')} />
      <div className="flex flex-col gap-5 lg:flex-row">
        <nav className="flex shrink-0 flex-row flex-wrap gap-1 lg:w-56 lg:flex-col">
          {TABS.map((x) => (
            <button
              key={x.id}
              type="button"
              onClick={() => openSettings(x.id)}
              className={cx(
                'flex h-10 items-center gap-2.5 rounded-xl px-3 text-sm transition-colors',
                tab === x.id
                  ? 'bg-white/[0.07] text-white'
                  : 'text-ink-300 hover:bg-white/[0.04] hover:text-white',
              )}
            >
              <span className={tab === x.id ? 'text-brand-300' : ''}>{x.icon}</span>
              {t(`settings.tab.${x.id}`)}
            </button>
          ))}
        </nav>
        <Card className="min-w-0 flex-1" title={t(`settings.tab.${tab}`)}>
          {tab === 'devices' && <DevicesTab />}
          {tab === 'performance' && <PerformanceTab />}
          {tab === 'hotkeys' && <HotkeysTab />}
          {tab === 'general' && <GeneralTab />}
          {tab === 'backup' && <BackupTab />}
          {tab === 'diagnostics' && <Diagnostics />}
          {tab === 'about' && <AboutTab />}
        </Card>
      </div>
    </div>
  );
}
