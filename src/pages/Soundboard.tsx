import { useMemo, useState } from 'react';
import { Headphones, LayoutGrid, Pencil, Play, Plus, Square, Trash2, Upload } from 'lucide-react';
import { api, AUDIO_EXTENSIONS, pickFiles } from '../lib/api';
import { useStore, useT } from '../lib/store';
import { useMeterFrame } from '../lib/meters';
import { fmtPct, fmtSeconds } from '../lib/format';
import { findDuplicates } from '../lib/hotkey';
import type { SoundEntry } from '../lib/types';
import { HotkeyInput, KeyChip } from '../components/audio';
import {
  Button,
  Empty,
  IconButton,
  Modal,
  PageHeader,
  PromptDialog,
  Select,
  Slider,
  Switch,
  TextInput,
} from '../components/ui';
import { cx } from '../lib/cx';

const COLORS: Record<string, string> = {
  violet: 'from-violet-500 to-indigo-500',
  cyan: 'from-cyan-400 to-sky-500',
  emerald: 'from-emerald-400 to-teal-500',
  amber: 'from-amber-400 to-orange-500',
  rose: 'from-rose-400 to-pink-500',
  fuchsia: 'from-fuchsia-500 to-purple-500',
  lime: 'from-lime-400 to-green-500',
  slate: 'from-slate-400 to-slate-600',
};

function EditSound({ sound, onClose }: { sound: SoundEntry; onClose: () => void }) {
  const t = useT();
  const categories = useStore((s) => s.soundboard.categories);
  const sounds = useStore((s) => s.soundboard.sounds);
  const reportError = useStore((s) => s.reportError);
  const [draft, setDraft] = useState<SoundEntry>(sound);
  const otherKeys = sounds.filter((s) => s.id !== sound.id).map((s) => s.hotkey);
  const conflict = !!draft.hotkey && findDuplicates([...otherKeys, draft.hotkey]).has(draft.hotkey);
  const save = async () => {
    try {
      const updated = await api.updateSound(draft);
      const sb = useStore.getState().soundboard;
      useStore.setState({
        soundboard: { ...sb, sounds: sb.sounds.map((s) => (s.id === updated.id ? updated : s)) },
      });
      onClose();
    } catch (e) {
      reportError(e);
    }
  };
  return (
    <Modal
      open
      onClose={onClose}
      title={t('sb.edit')}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            {t('common.cancel')}
          </Button>
          <Button variant="primary" onClick={save} disabled={!draft.name.trim() || conflict}>
            {t('common.save')}
          </Button>
        </>
      }
    >
      <div className="flex flex-col gap-5">
        <TextInput
          label={t('common.name')}
          value={draft.name}
          onChange={(name) => setDraft({ ...draft, name })}
        />
        <Select
          label={t('sb.category')}
          value={draft.category ?? ''}
          onChange={(v) => setDraft({ ...draft, category: v || null })}
          options={[
            { value: '', label: t('sb.uncategorized') },
            ...categories.map((c) => ({ value: c.id, label: c.name })),
          ]}
        />
        <div>
          <div className="mb-2 text-[13px] font-medium text-ink-200">{t('sb.color')}</div>
          <div className="flex flex-wrap gap-2">
            {Object.keys(COLORS).map((c) => (
              <button
                key={c}
                type="button"
                aria-label={c}
                onClick={() => setDraft({ ...draft, color: c })}
                className={cx(
                  'size-8 rounded-full bg-gradient-to-br ring-2 transition-transform hover:scale-110',
                  COLORS[c],
                  draft.color === c ? 'ring-white' : 'ring-transparent',
                )}
              />
            ))}
          </div>
        </div>
        <Slider
          label={t('studio.outputVolume')}
          value={draft.volume}
          min={0}
          max={2}
          step={0.01}
          center={1}
          format={fmtPct}
          onChange={(volume) => setDraft({ ...draft, volume })}
        />
        <div>
          <div className="mb-2 text-[13px] font-medium text-ink-200">{t('sb.hotkey')}</div>
          <HotkeyInput
            value={draft.hotkey}
            conflict={conflict}
            onChange={(hotkey) => setDraft({ ...draft, hotkey })}
          />
        </div>
      </div>
    </Modal>
  );
}

export default function Soundboard() {
  const t = useT();
  const sb = useStore((s) => s.soundboard);
  const audio = useStore((s) => s.settings!.audio);
  const patchAudio = useStore((s) => s.patchAudio);
  const running = useStore((s) => s.status.state === 'running');
  const startEngine = useStore((s) => s.startEngine);
  const reportError = useStore((s) => s.reportError);
  const toast = useStore((s) => s.toast);
  const f = useMeterFrame(15);
  const [cat, setCat] = useState<string>('all');
  const [editing, setEditing] = useState<SoundEntry | null>(null);
  const [prompt, setPrompt] = useState<null | 'category' | 'profile' | 'rename'>(null);
  const [profileId, setProfileId] = useState('');

  const playing = useMemo(() => new Map(f.playing.map((p) => [p.id, p.progress])), [f.playing]);
  const shown = sb.sounds.filter((s) =>
    cat === 'all' ? true : cat === 'none' ? !s.category : s.category === cat,
  );
  const setSb = (soundboard: typeof sb) => useStore.setState({ soundboard });

  const importSounds = async () => {
    const paths = await pickFiles([{ name: 'Audio', extensions: AUDIO_EXTENSIONS }], true);
    if (!paths.length) return;
    try {
      const r = await api.importSounds(paths, cat !== 'all' && cat !== 'none' ? cat : null);
      const cur = useStore.getState().soundboard;
      setSb({ ...cur, sounds: [...cur.sounds, ...r.imported] });
      if (r.imported.length) toast('success', t('sb.imported', { count: r.imported.length }));
      if (r.errors.length)
        toast(
          'error',
          `${t('sb.importErrors', { count: r.errors.length })}: ${r.errors.map((e) => e.message).join(' · ')}`,
        );
    } catch (e) {
      reportError(e);
    }
  };

  const toggle = async (s: SoundEntry) => {
    try {
      if (playing.has(s.id)) await api.stopSound(s.id);
      else await api.playSound(s.id);
    } catch (e) {
      reportError(e);
    }
  };

  const remove = async (s: SoundEntry) => {
    if (!window.confirm(t('common.confirmDelete', { name: s.name }))) return;
    try {
      await api.deleteSound(s.id);
      const cur = useStore.getState().soundboard;
      setSb({ ...cur, sounds: cur.sounds.filter((x) => x.id !== s.id) });
    } catch (e) {
      reportError(e);
    }
  };

  const addCategory = async (name: string) => {
    try {
      const c = await api.addCategory(name);
      const cur = useStore.getState().soundboard;
      setSb({ ...cur, categories: [...cur.categories, c] });
      setCat(c.id);
    } catch (e) {
      reportError(e);
    }
  };
  const renameCategory = async (name: string) => {
    try {
      await api.renameCategory(cat, name);
      const cur = useStore.getState().soundboard;
      setSb({ ...cur, categories: cur.categories.map((c) => (c.id === cat ? { ...c, name } : c)) });
    } catch (e) {
      reportError(e);
    }
  };
  const deleteCategory = async () => {
    const c = sb.categories.find((x) => x.id === cat);
    if (!c || !window.confirm(t('common.confirmDelete', { name: c.name }))) return;
    try {
      await api.deleteCategory(cat);
      const cur = useStore.getState().soundboard;
      setSb({
        ...cur,
        categories: cur.categories.filter((x) => x.id !== cat),
        sounds: cur.sounds.map((s) => (s.category === cat ? { ...s, category: null } : s)),
      });
      setCat('all');
    } catch (e) {
      reportError(e);
    }
  };
  const saveProfile = async (name: string) => {
    try {
      const p = await api.saveSoundboardProfile(name);
      const cur = useStore.getState().soundboard;
      setSb({ ...cur, profiles: [...cur.profiles, p] });
      setProfileId(p.id);
      toast('success', t('toast.saved'));
    } catch (e) {
      reportError(e);
    }
  };
  const loadProfile = async () => {
    if (!profileId) return;
    try {
      setSb(await api.loadSoundboardProfile(profileId));
      setCat('all');
      toast('success', t('toast.profileApplied'));
    } catch (e) {
      reportError(e);
    }
  };
  const deleteProfile = async () => {
    const p = sb.profiles.find((x) => x.id === profileId);
    if (!p || !window.confirm(t('common.confirmDelete', { name: p.name }))) return;
    try {
      await api.deleteSoundboardProfile(profileId);
      const cur = useStore.getState().soundboard;
      setSb({ ...cur, profiles: cur.profiles.filter((x) => x.id !== profileId) });
      setProfileId('');
    } catch (e) {
      reportError(e);
    }
  };

  const tabs = [
    { id: 'all', name: t('common.all') },
    ...sb.categories.map((c) => ({ id: c.id, name: c.name })),
    { id: 'none', name: t('sb.uncategorized') },
  ];
  const isCustomCat = cat !== 'all' && cat !== 'none';

  return (
    <div className="mx-auto max-w-[1400px]">
      <PageHeader
        title={t('sb.title')}
        subtitle={t('sb.subtitle')}
        actions={
          <>
            <Button
              variant="danger"
              icon={<Square className="size-4" />}
              onClick={() => api.stopAllSounds().catch(reportError)}
            >
              {t('sb.stopAll')}
            </Button>
            <Button variant="primary" icon={<Upload className="size-4" />} onClick={importSounds}>
              {t('sb.import')}
            </Button>
          </>
        }
      />

      {!running && (
        <div className="mb-5 flex flex-wrap items-center gap-4 rounded-2xl border border-amber-400/20 bg-amber-500/10 px-4 py-3">
          <p className="flex-1 text-sm text-amber-100">{t('sb.engineOff')}</p>
          <Button variant="secondary" size="sm" onClick={() => startEngine()}>
            {t('engine.start')}
          </Button>
        </div>
      )}

      <div className="surface mb-5 grid grid-cols-1 items-center gap-5 p-5 lg:grid-cols-3">
        <Slider
          label={t('sb.volume')}
          value={audio.soundboardVolume}
          min={0}
          max={2}
          step={0.01}
          center={0.8}
          format={fmtPct}
          onChange={(v) => patchAudio({ soundboardVolume: v })}
        />
        <Switch
          label={t('sb.hearMyself')}
          checked={audio.hearSoundboard}
          onChange={(v) => patchAudio({ hearSoundboard: v })}
        />
        <div className="flex items-end gap-2">
          <div className="flex-1">
            <Select
              label={t('sb.profiles')}
              value={profileId}
              onChange={setProfileId}
              options={[
                { value: '', label: '—' },
                ...sb.profiles.map((p) => ({ value: p.id, label: p.name })),
              ]}
            />
          </div>
          <Button variant="secondary" disabled={!profileId} onClick={loadProfile}>
            {t('sb.loadProfile')}
          </Button>
          <IconButton
            label={t('common.delete')}
            disabled={!profileId}
            onClick={deleteProfile}
            className="size-11"
          >
            <Trash2 className="size-4" />
          </IconButton>
          <IconButton label={t('sb.saveProfile')} onClick={() => setPrompt('profile')} className="size-11">
            <Plus className="size-4" />
          </IconButton>
        </div>
      </div>

      <div className="mb-5 flex flex-wrap items-center gap-2">
        {tabs.map((tab) => (
          <button
            key={tab.id}
            type="button"
            onClick={() => setCat(tab.id)}
            className={cx(
              'rounded-full border px-4 py-1.5 text-xs font-medium transition-colors',
              cat === tab.id
                ? 'border-brand-400/50 bg-brand-500/20 text-white'
                : 'border-white/[0.08] text-ink-300 hover:text-white',
            )}
          >
            <bdi>{tab.name}</bdi>
          </button>
        ))}
        <button
          type="button"
          onClick={() => setPrompt('category')}
          className="flex items-center gap-1 rounded-full border border-dashed border-white/15 px-3 py-1.5 text-xs text-ink-300 hover:text-white"
        >
          <Plus className="size-3.5" />
          {t('sb.addCategory')}
        </button>
        {isCustomCat && (
          <div className="ms-auto flex gap-1">
            <IconButton label={t('common.rename')} onClick={() => setPrompt('rename')}>
              <Pencil className="size-4" />
            </IconButton>
            <IconButton label={t('common.delete')} onClick={deleteCategory}>
              <Trash2 className="size-4" />
            </IconButton>
          </div>
        )}
      </div>

      {shown.length === 0 ? (
        <Empty
          icon={<LayoutGrid className="size-6" />}
          title={t('sb.empty')}
          hint={t('sb.emptyHint')}
          action={
            <Button variant="primary" icon={<Upload className="size-4" />} onClick={importSounds}>
              {t('sb.import')}
            </Button>
          }
        />
      ) : (
        <div className="grid grid-cols-2 gap-3 md:grid-cols-3 xl:grid-cols-4 2xl:grid-cols-5">
          {shown.map((s) => {
            const progress = playing.get(s.id);
            const isPlaying = progress !== undefined;
            return (
              <div
                key={s.id}
                className={cx(
                  'group relative overflow-hidden rounded-2xl border bg-white/[0.025] p-4 transition-all',
                  isPlaying ? 'border-white/25 shadow-glow' : 'border-white/[0.07] hover:border-white/15',
                )}
              >
                <div
                  className={cx(
                    'pointer-events-none absolute -top-10 -end-10 size-28 rounded-full bg-gradient-to-br opacity-25 blur-2xl',
                    COLORS[s.color] ?? COLORS.violet,
                  )}
                />
                <div className="relative flex items-start gap-3">
                  <button
                    type="button"
                    onClick={() => toggle(s)}
                    aria-label={isPlaying ? t('sb.stop') : t('sb.play')}
                    className={cx(
                      'flex size-12 shrink-0 items-center justify-center rounded-xl bg-gradient-to-br text-white shadow-lg transition-transform hover:scale-105 active:scale-95',
                      COLORS[s.color] ?? COLORS.violet,
                    )}
                  >
                    {isPlaying ? (
                      <Square className="size-5 fill-current" />
                    ) : (
                      <Play className="size-5 fill-current" />
                    )}
                  </button>
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-sm font-semibold text-white">
                      <bdi>{s.name}</bdi>
                    </div>
                    <div className="mt-1 flex items-center gap-2 text-[11px] text-ink-400">
                      <bdi dir="ltr">{fmtSeconds(s.duration)}</bdi>
                      <KeyChip acc={s.hotkey} />
                    </div>
                  </div>
                </div>
                <div className="relative mt-4 h-1 overflow-hidden rounded-full bg-white/[0.06]">
                  <div
                    className={cx(
                      'h-full origin-[left] rounded-full bg-gradient-to-r rtl:origin-[right]',
                      COLORS[s.color] ?? COLORS.violet,
                    )}
                    style={{ transform: `scaleX(${progress ?? 0})` }}
                  />
                </div>
                <div className="relative mt-3 flex items-center justify-end gap-1 opacity-70 transition-opacity group-hover:opacity-100">
                  <IconButton
                    label={t('sb.preview')}
                    onClick={() => api.previewSound(s.id).catch(reportError)}
                  >
                    <Headphones className="size-4" />
                  </IconButton>
                  <IconButton label={t('sb.edit')} onClick={() => setEditing(s)}>
                    <Pencil className="size-4" />
                  </IconButton>
                  <IconButton label={t('common.delete')} onClick={() => remove(s)}>
                    <Trash2 className="size-4" />
                  </IconButton>
                </div>
              </div>
            );
          })}
        </div>
      )}

      {editing && <EditSound sound={editing} onClose={() => setEditing(null)} />}
      <PromptDialog
        open={prompt === 'category'}
        title={t('sb.addCategory')}
        label={t('sb.categoryName')}
        confirm={t('common.save')}
        cancel={t('common.cancel')}
        onSubmit={addCategory}
        onClose={() => setPrompt(null)}
      />
      <PromptDialog
        open={prompt === 'rename'}
        title={t('common.rename')}
        label={t('sb.categoryName')}
        initial={sb.categories.find((c) => c.id === cat)?.name ?? ''}
        confirm={t('common.save')}
        cancel={t('common.cancel')}
        onSubmit={renameCategory}
        onClose={() => setPrompt(null)}
      />
      <PromptDialog
        open={prompt === 'profile'}
        title={t('sb.saveProfile')}
        label={t('sb.profileName')}
        confirm={t('common.save')}
        cancel={t('common.cancel')}
        onSubmit={saveProfile}
        onClose={() => setPrompt(null)}
      />
    </div>
  );
}
