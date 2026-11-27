import type { ReactNode } from 'react';
import {
  AudioWaveform,
  Bot,
  Disc3,
  Flame,
  Mountain,
  Radio,
  Repeat,
  Shuffle,
  Sparkles,
  Speaker,
  Sun,
  Waves,
  Wind,
  Zap,
} from 'lucide-react';
import { useStore, useT } from '../lib/store';
import { fmtDb, fmtHz, fmtMs, fmtPct, fmtSigned } from '../lib/format';
import type { VoiceSettings } from '../lib/types';
import { Collapsible, Segmented, Slider, Switch } from './ui';

const VOICE_EQ_LABELS = ['100 Hz', '400 Hz', '1 kHz', '3 kHz', '8 kHz'];

function Grid({ children }: { children: ReactNode }) {
  return <div className="grid grid-cols-1 gap-x-8 gap-y-4 md:grid-cols-2">{children}</div>;
}

export default function EffectsLibrary() {
  const t = useT();
  const v = useStore((s) => s.settings!.voice.settings);
  const patch = useStore((s) => s.patchVoiceSettings);
  const up = (fn: (x: VoiceSettings) => void) =>
    patch((x) => {
      fn(x);
      return x;
    });
  const sw = (checked: boolean, onChange: (b: boolean) => void) => (
    <span onClick={(e) => e.stopPropagation()} className="flex items-center">
      <Switch size="sm" checked={checked} onChange={onChange} />
    </span>
  );
  const pct = fmtPct;

  return (
    <div className="flex flex-col gap-3">
      <Collapsible
        title={t('fx.pitch')}
        icon={<AudioWaveform className="size-4" />}
        right={sw(v.pitch.enabled, (b) => up((x) => (x.pitch.enabled = b)))}
      >
        <div className="flex flex-col gap-4">
          <Segmented
            size="sm"
            value={v.pitch.mode}
            onChange={(m) => up((x) => ((x.pitch.mode = m), (x.pitch.enabled = true)))}
            options={(['normal', 'robot', 'whisper'] as const).map((m) => ({
              value: m,
              label: t(`fx.mode.${m}`),
            }))}
          />
          <Grid>
            <Slider
              label={t('ctl.pitch')}
              value={v.pitch.semitones}
              min={-12}
              max={12}
              step={0.5}
              center={0}
              format={(n) => fmtSigned(n, 1, t('ctl.semitones'))}
              onChange={(n) => up((x) => (x.pitch.semitones = n))}
              disabled={v.pitch.mode !== 'normal'}
            />
            <Slider
              label={t('ctl.formant')}
              value={v.pitch.formant}
              min={-12}
              max={12}
              step={0.5}
              center={0}
              format={(n) => fmtSigned(n, 1, t('ctl.semitones'))}
              onChange={(n) => up((x) => (x.pitch.formant = n))}
            />
            {v.pitch.mode === 'robot' && (
              <Slider
                label={t('fx.robotPitch')}
                value={v.pitch.robotPitchHz}
                min={40}
                max={400}
                step={1}
                format={fmtHz}
                onChange={(n) => up((x) => (x.pitch.robotPitchHz = n))}
              />
            )}
          </Grid>
        </div>
      </Collapsible>

      <Collapsible
        title={t('fx.robot')}
        icon={<Bot className="size-4" />}
        right={sw(v.robot.enabled, (b) => up((x) => (x.robot.enabled = b)))}
      >
        <Grid>
          <Slider
            label={t('fx.carrier')}
            value={v.robot.freqHz}
            min={5}
            max={600}
            step={1}
            format={fmtHz}
            onChange={(n) => up((x) => (x.robot.freqHz = n))}
          />
          <Slider
            label={t('fx.depth')}
            value={v.robot.depth}
            min={0}
            max={1}
            format={pct}
            onChange={(n) => up((x) => (x.robot.depth = n))}
          />
        </Grid>
      </Collapsible>

      <Collapsible
        title={t('fx.distortion')}
        icon={<Flame className="size-4" />}
        right={sw(v.distortion.enabled, (b) => up((x) => (x.distortion.enabled = b)))}
      >
        <div className="flex flex-col gap-4">
          <Segmented
            size="sm"
            value={v.distortion.kind}
            onChange={(k) => up((x) => (x.distortion.kind = k))}
            options={(['soft', 'hard', 'fuzz'] as const).map((k) => ({ value: k, label: t(`fx.kind.${k}`) }))}
          />
          <Grid>
            <Slider
              label={t('fx.drive')}
              value={v.distortion.driveDb}
              min={0}
              max={40}
              step={0.5}
              format={(n) => fmtDb(n, 0)}
              onChange={(n) => up((x) => (x.distortion.driveDb = n))}
            />
            <Slider
              label={t('fx.tone')}
              value={v.distortion.toneHz}
              min={500}
              max={14000}
              step={50}
              format={fmtHz}
              onChange={(n) => up((x) => (x.distortion.toneHz = n))}
            />
            <Slider
              label={t('fx.mix')}
              value={v.distortion.mix}
              min={0}
              max={1}
              format={pct}
              onChange={(n) => up((x) => (x.distortion.mix = n))}
            />
          </Grid>
        </div>
      </Collapsible>

      <Collapsible
        title={t('fx.bitcrush')}
        icon={<Zap className="size-4" />}
        right={sw(v.bitcrush.enabled, (b) => up((x) => (x.bitcrush.enabled = b)))}
      >
        <Grid>
          <Slider
            label={t('fx.bits')}
            value={v.bitcrush.bits}
            min={2}
            max={16}
            step={1}
            format={(n) => `${n.toFixed(0)}`}
            onChange={(n) => up((x) => (x.bitcrush.bits = n))}
          />
          <Slider
            label={t('fx.downsample')}
            value={v.bitcrush.downsample}
            min={1}
            max={32}
            step={1}
            format={(n) => `×${n.toFixed(0)}`}
            onChange={(n) => up((x) => (x.bitcrush.downsample = n))}
          />
          <Slider
            label={t('fx.mix')}
            value={v.bitcrush.mix}
            min={0}
            max={1}
            format={pct}
            onChange={(n) => up((x) => (x.bitcrush.mix = n))}
          />
        </Grid>
      </Collapsible>

      <Collapsible
        title={t('fx.band')}
        icon={<Radio className="size-4" />}
        right={sw(v.band.enabled, (b) => up((x) => (x.band.enabled = b)))}
      >
        <div className="flex flex-col gap-4">
          <Segmented
            size="sm"
            value={v.band.mode}
            onChange={(m) => up((x) => ((x.band.mode = m), (x.band.enabled = true)))}
            options={(['radio', 'telephone', 'walkie_talkie', 'megaphone'] as const).map((m) => ({
              value: m,
              label: t(`fx.band.${m}`),
            }))}
          />
          <Grid>
            <Slider
              label={t('fx.mix')}
              value={v.band.mix}
              min={0}
              max={1}
              format={pct}
              onChange={(n) => up((x) => (x.band.mix = n))}
            />
          </Grid>
        </div>
      </Collapsible>

      <Collapsible
        title={t('fx.eq')}
        icon={<Sparkles className="size-4" />}
        right={sw(v.eq.enabled, (b) => up((x) => (x.eq.enabled = b)))}
      >
        <div className="grid grid-cols-5 gap-4">
          {v.eq.bands.map((g, i) => (
            <Slider
              key={i}
              label={<bdi dir="ltr">{VOICE_EQ_LABELS[i]}</bdi>}
              value={g}
              min={-12}
              max={12}
              step={0.5}
              center={0}
              format={(n) => fmtDb(n)}
              onChange={(n) => up((x) => (x.eq.bands[i] = n))}
            />
          ))}
        </div>
      </Collapsible>

      <Collapsible
        title={t('fx.bass')}
        icon={<Mountain className="size-4" />}
        right={sw(v.bass.enabled, (b) => up((x) => (x.bass.enabled = b)))}
      >
        <Grid>
          <Slider
            label={t('fx.gain')}
            value={v.bass.gainDb}
            min={-12}
            max={15}
            step={0.5}
            center={0}
            format={(n) => fmtDb(n)}
            onChange={(n) => up((x) => (x.bass.gainDb = n))}
          />
          <Slider
            label={t('adv.frequency')}
            value={v.bass.freqHz}
            min={40}
            max={500}
            step={5}
            format={fmtHz}
            onChange={(n) => up((x) => (x.bass.freqHz = n))}
          />
        </Grid>
      </Collapsible>

      <Collapsible
        title={t('fx.treble')}
        icon={<Sun className="size-4" />}
        right={sw(v.treble.enabled, (b) => up((x) => (x.treble.enabled = b)))}
      >
        <Grid>
          <Slider
            label={t('fx.gain')}
            value={v.treble.gainDb}
            min={-12}
            max={15}
            step={0.5}
            center={0}
            format={(n) => fmtDb(n)}
            onChange={(n) => up((x) => (x.treble.gainDb = n))}
          />
          <Slider
            label={t('adv.frequency')}
            value={v.treble.freqHz}
            min={1500}
            max={14000}
            step={100}
            format={fmtHz}
            onChange={(n) => up((x) => (x.treble.freqHz = n))}
          />
        </Grid>
      </Collapsible>

      <Collapsible
        title={t('fx.chorus')}
        icon={<Waves className="size-4" />}
        right={sw(v.chorus.enabled, (b) => up((x) => (x.chorus.enabled = b)))}
      >
        <Grid>
          <Slider
            label={t('fx.rate')}
            value={v.chorus.rateHz}
            min={0.05}
            max={8}
            step={0.05}
            format={(n) => `${n.toFixed(2)} Hz`}
            onChange={(n) => up((x) => (x.chorus.rateHz = n))}
          />
          <Slider
            label={t('fx.depth')}
            value={v.chorus.depthMs}
            min={0}
            max={10}
            step={0.1}
            format={(n) => `${n.toFixed(1)} ms`}
            onChange={(n) => up((x) => (x.chorus.depthMs = n))}
          />
          <Slider
            label={t('fx.mix')}
            value={v.chorus.mix}
            min={0}
            max={1}
            format={pct}
            onChange={(n) => up((x) => (x.chorus.mix = n))}
          />
        </Grid>
      </Collapsible>

      <Collapsible
        title={t('fx.flanger')}
        icon={<Wind className="size-4" />}
        right={sw(v.flanger.enabled, (b) => up((x) => (x.flanger.enabled = b)))}
      >
        <Grid>
          <Slider
            label={t('fx.rate')}
            value={v.flanger.rateHz}
            min={0.02}
            max={5}
            step={0.01}
            format={(n) => `${n.toFixed(2)} Hz`}
            onChange={(n) => up((x) => (x.flanger.rateHz = n))}
          />
          <Slider
            label={t('fx.depth')}
            value={v.flanger.depthMs}
            min={0.1}
            max={10}
            step={0.1}
            format={(n) => `${n.toFixed(1)} ms`}
            onChange={(n) => up((x) => (x.flanger.depthMs = n))}
          />
          <Slider
            label={t('fx.feedback')}
            value={v.flanger.feedback}
            min={-0.95}
            max={0.95}
            step={0.01}
            center={0}
            format={pct}
            onChange={(n) => up((x) => (x.flanger.feedback = n))}
          />
          <Slider
            label={t('fx.mix')}
            value={v.flanger.mix}
            min={0}
            max={1}
            format={pct}
            onChange={(n) => up((x) => (x.flanger.mix = n))}
          />
        </Grid>
      </Collapsible>

      <Collapsible
        title={t('fx.phaser')}
        icon={<Disc3 className="size-4" />}
        right={sw(v.phaser.enabled, (b) => up((x) => (x.phaser.enabled = b)))}
      >
        <Grid>
          <Slider
            label={t('fx.rate')}
            value={v.phaser.rateHz}
            min={0.02}
            max={8}
            step={0.01}
            format={(n) => `${n.toFixed(2)} Hz`}
            onChange={(n) => up((x) => (x.phaser.rateHz = n))}
          />
          <Slider
            label={t('fx.depth')}
            value={v.phaser.depth}
            min={0}
            max={1}
            format={pct}
            onChange={(n) => up((x) => (x.phaser.depth = n))}
          />
          <Slider
            label={t('fx.feedback')}
            value={v.phaser.feedback}
            min={0}
            max={0.9}
            format={pct}
            onChange={(n) => up((x) => (x.phaser.feedback = n))}
          />
          <Slider
            label={t('fx.mix')}
            value={v.phaser.mix}
            min={0}
            max={1}
            format={pct}
            onChange={(n) => up((x) => (x.phaser.mix = n))}
          />
        </Grid>
      </Collapsible>

      <Collapsible
        title={t('fx.echo')}
        icon={<Repeat className="size-4" />}
        right={sw(v.echo.enabled, (b) => up((x) => (x.echo.enabled = b)))}
      >
        <Grid>
          <Slider
            label={t('fx.time')}
            value={v.echo.timeMs}
            min={20}
            max={1500}
            step={5}
            format={fmtMs}
            onChange={(n) => up((x) => (x.echo.timeMs = n))}
          />
          <Slider
            label={t('fx.feedback')}
            value={v.echo.feedback}
            min={0}
            max={0.9}
            format={pct}
            onChange={(n) => up((x) => (x.echo.feedback = n))}
          />
          <Slider
            label={t('fx.damping')}
            value={v.echo.dampingHz}
            min={800}
            max={16000}
            step={100}
            format={fmtHz}
            onChange={(n) => up((x) => (x.echo.dampingHz = n))}
          />
          <Slider
            label={t('fx.mix')}
            value={v.echo.mix}
            min={0}
            max={1}
            format={pct}
            onChange={(n) => up((x) => (x.echo.mix = n))}
          />
        </Grid>
      </Collapsible>

      <Collapsible
        title={t('fx.delay')}
        icon={<Shuffle className="size-4" />}
        right={sw(v.delay.enabled, (b) => up((x) => (x.delay.enabled = b)))}
      >
        <Grid>
          <Slider
            label={t('fx.time')}
            value={v.delay.timeMs}
            min={20}
            max={1500}
            step={5}
            format={fmtMs}
            onChange={(n) => up((x) => (x.delay.timeMs = n))}
          />
          <Slider
            label={t('fx.feedback')}
            value={v.delay.feedback}
            min={0}
            max={0.9}
            format={pct}
            onChange={(n) => up((x) => (x.delay.feedback = n))}
          />
          <Slider
            label={t('fx.mix')}
            value={v.delay.mix}
            min={0}
            max={1}
            format={pct}
            onChange={(n) => up((x) => (x.delay.mix = n))}
          />
          <Switch
            label={t('fx.pingPong')}
            checked={v.delay.pingPong}
            onChange={(b) => up((x) => (x.delay.pingPong = b))}
          />
        </Grid>
      </Collapsible>

      <Collapsible
        title={t('fx.reverb')}
        icon={<Speaker className="size-4" />}
        right={sw(v.reverb.enabled, (b) => up((x) => (x.reverb.enabled = b)))}
      >
        <Grid>
          <Slider
            label={t('fx.size')}
            value={v.reverb.size}
            min={0}
            max={1}
            format={pct}
            onChange={(n) => up((x) => (x.reverb.size = n))}
          />
          <Slider
            label={t('fx.damping')}
            value={v.reverb.damping}
            min={0}
            max={1}
            format={pct}
            onChange={(n) => up((x) => (x.reverb.damping = n))}
          />
          <Slider
            label={t('fx.width')}
            value={v.reverb.width}
            min={0}
            max={1}
            format={pct}
            onChange={(n) => up((x) => (x.reverb.width = n))}
          />
          <Slider
            label={t('fx.predelay')}
            value={v.reverb.predelayMs}
            min={0}
            max={200}
            step={1}
            format={fmtMs}
            onChange={(n) => up((x) => (x.reverb.predelayMs = n))}
          />
          <Slider
            label={t('fx.mix')}
            value={v.reverb.mix}
            min={0}
            max={1}
            format={pct}
            onChange={(n) => up((x) => (x.reverb.mix = n))}
          />
        </Grid>
      </Collapsible>

      <Collapsible
        title={t('fx.stereo')}
        icon={<Speaker className="size-4" />}
        right={sw(v.stereo.enabled, (b) => up((x) => (x.stereo.enabled = b)))}
      >
        <div className="flex flex-col gap-3">
          <Grid>
            <Slider
              label={t('fx.width')}
              value={v.stereo.width}
              min={0}
              max={2}
              step={0.01}
              center={1}
              format={pct}
              onChange={(n) => up((x) => (x.stereo.width = n))}
            />
            <Slider
              label={t('fx.haas')}
              value={v.stereo.haasMs}
              min={0}
              max={30}
              step={0.5}
              format={(n) => `${n.toFixed(1)} ms`}
              onChange={(n) => up((x) => (x.stereo.haasMs = n))}
            />
          </Grid>
          <p className="text-xs text-amber-200/80">{t('fx.stereoNote')}</p>
        </div>
      </Collapsible>
    </div>
  );
}
