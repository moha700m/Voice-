import { useEffect, useState } from 'react';
import { Circle, Download, Play } from 'lucide-react';
import { api, pickSavePath } from '../lib/api';
import { useStore, useT } from '../lib/store';
import { useMeterFrame } from '../lib/meters';
import { Button, Card } from './ui';

export default function MicTest() {
  const t = useT();
  const running = useStore((s) => s.status.state === 'running');
  const ready = useStore((s) => s.recordingReady);
  const reportError = useStore((s) => s.reportError);
  const toast = useStore((s) => s.toast);
  const [recording, setRecording] = useState(false);
  const f = useMeterFrame(15);

  useEffect(() => {
    if (ready) setRecording(false);
  }, [ready]);

  const record = async () => {
    try {
      useStore.setState({ recordingReady: false });
      setRecording(true);
      await api.startTestRecording(5);
    } catch (e) {
      setRecording(false);
      reportError(e);
    }
  };
  const play = (which: 'before' | 'after') => api.playTestRecording(which).catch(reportError);
  const save = async (which: 'before' | 'after') => {
    const path = await pickSavePath(`voice-studio-${which}.wav`, [{ name: 'WAV', extensions: ['wav'] }]);
    if (!path) return;
    try {
      await api.saveTestRecording(which, path);
      toast('success', t('toast.saved'));
    } catch (e) {
      reportError(e);
    }
  };
  const progress = recording ? f.recording : ready ? 1 : 0;

  return (
    <Card title={t('test.title')} subtitle={t('test.desc')} icon={<Circle className="size-4" />}>
      <div className="flex flex-col gap-4">
        <div className="flex items-center gap-3">
          <Button
            variant={recording ? 'danger' : 'subtle'}
            onClick={record}
            disabled={!running || recording}
            icon={
              <span className={`size-2.5 rounded-full bg-rose-400 ${recording ? 'animate-pulse' : ''}`} />
            }
          >
            {recording ? t('test.recording') : t('test.record')}
          </Button>
          <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-white/[0.06]">
            <div
              className="brand-gradient h-full origin-[left] rounded-full transition-transform duration-150 rtl:origin-[right]"
              style={{ transform: `scaleX(${progress})` }}
            />
          </div>
        </div>
        {!running && <p className="text-xs text-ink-400">{t('test.needEngine')}</p>}
        {ready && !recording && <p className="text-xs text-emerald-300">{t('test.ready')}</p>}
        <div className="grid grid-cols-2 gap-2">
          {(['before', 'after'] as const).map((w) => (
            <div key={w} className="flex gap-2">
              <Button
                className="flex-1"
                variant={w === 'after' ? 'primary' : 'secondary'}
                disabled={!ready}
                onClick={() => play(w)}
                icon={<Play className="size-4" />}
              >
                {t(w === 'before' ? 'test.before' : 'test.after')}
              </Button>
              <Button
                variant="ghost"
                disabled={!ready}
                onClick={() => save(w)}
                aria-label={t('test.save')}
                title={t('test.save')}
              >
                <Download className="size-4" />
              </Button>
            </div>
          ))}
        </div>
      </div>
    </Card>
  );
}
