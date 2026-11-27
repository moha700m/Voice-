import {
  Activity,
  AudioWaveform,
  Ear,
  Gauge,
  ShieldCheck,
  SlidersHorizontal,
  Waves,
  Zap,
} from 'lucide-react';
import { useStore, useT } from '../lib/store';
import { useMeterFrame } from '../lib/meters';
import { fmtDb, fmtHz, fmtMs, fmtPct } from '../lib/format';
import type { MicSettings } from '../lib/types';
import { Badge, Collapsible, Slider, Switch } from './ui';

const MIC_EQ_LABELS = ['100 Hz', '250 Hz', '1 kHz', '3.5 kHz', '10 kHz'];

function Grid({ children }: { children: React.ReactNode }) {
  return <div className="grid grid-cols-1 gap-x-8 gap-y-4 md:grid-cols-2">{children}</div>;
}

export default function AdvancedMic() {
  const t = useT();
  const mic = useStore((s) => s.settings!.mic);
  const setMic = useStore((s) => s.setMic);
  const f = useMeterFrame(8);
  const up = (fn: (m: MicSettings) => void) => {
    const m = structuredClone(mic);
    fn(m);
    setMic(m);
  };
  const toggle = (label: string, checked: boolean, onChange: (v: boolean) => void) => (
    <span onClick={(e) => e.stopPropagation()} className="flex items-center" aria-label={label}>
      <Switch size="sm" checked={checked} onChange={onChange} />
    </span>
  );
  const n = mic.noise;
  return (
    <div className="flex flex-col gap-3">
      <Collapsible
        title={t('adv.noise')}
        icon={<Waves className="size-4" />}
        right={n.custom ? <Badge tone="brand">{t('noise.customActive')}</Badge> : undefined}
      >
        <div className="flex flex-col gap-4">
          <Switch
            label={t('adv.custom')}
            checked={n.custom}
            onChange={(v) => up((m) => (m.noise.custom = v))}
          />
          <Grid>
            <Slider
              label={t('adv.strength')}
              value={n.strength}
              min={0}
              max={1}
              step={0.01}
              disabled={!n.custom}
              format={fmtPct}
              onChange={(v) => up((m) => (m.noise.strength = v))}
            />
            <Slider
              label={t('adv.vadThreshold')}
              value={n.vadThreshold}
              min={0.1}
              max={0.9}
              step={0.01}
              disabled={!n.custom || !n.vadGate}
              format={fmtPct}
              onChange={(v) => up((m) => (m.noise.vadThreshold = v))}
            />
            <Switch
              label={t('adv.vadGate')}
              checked={n.vadGate}
              disabled={!n.custom}
              onChange={(v) => up((m) => (m.noise.vadGate = v))}
            />
            <Slider
              label={t('adv.vadRange')}
              value={n.vadGateRangeDb}
              min={-60}
              max={0}
              step={1}
              disabled={!n.custom || !n.vadGate}
              format={(v) => fmtDb(v, 0)}
              onChange={(v) => up((m) => (m.noise.vadGateRangeDb = v))}
            />
            <Switch
              label={t('adv.stationary')}
              checked={n.stationary}
              disabled={!n.custom}
              onChange={(v) => up((m) => (m.noise.stationary = v))}
            />
            <Slider
              label={t('adv.stationaryFloor')}
              value={n.stationaryFloorDb}
              min={-40}
              max={0}
              step={1}
              disabled={!n.custom || !n.stationary}
              format={(v) => fmtDb(v, 0)}
              onChange={(v) => up((m) => (m.noise.stationaryFloorDb = v))}
            />
          </Grid>
        </div>
      </Collapsible>

      <Collapsible
        title={t('adv.hpf')}
        icon={<SlidersHorizontal className="size-4" />}
        right={toggle(t('adv.hpf'), mic.hpf.enabled, (v) => up((m) => (m.hpf.enabled = v)))}
      >
        <Grid>
          <Slider
            label={t('adv.hpfFreq')}
            value={mic.hpf.freqHz}
            min={20}
            max={300}
            step={1}
            format={fmtHz}
            onChange={(v) => up((m) => (m.hpf.freqHz = v))}
          />
        </Grid>
      </Collapsible>

      <Collapsible
        title={t('adv.gate')}
        icon={<ShieldCheck className="size-4" />}
        right={toggle(t('adv.gate'), mic.gate.enabled, (v) => up((m) => (m.gate.enabled = v)))}
      >
        <Grid>
          <Slider
            label={t('adv.threshold')}
            value={mic.gate.thresholdDb}
            min={-90}
            max={-10}
            step={1}
            format={(v) => fmtDb(v, 0)}
            onChange={(v) => up((m) => (m.gate.thresholdDb = v))}
          />
          <Slider
            label={t('adv.range')}
            value={mic.gate.rangeDb}
            min={-90}
            max={0}
            step={1}
            format={(v) => fmtDb(v, 0)}
            onChange={(v) => up((m) => (m.gate.rangeDb = v))}
          />
          <Slider
            label={t('adv.attack')}
            value={mic.gate.attackMs}
            min={0.1}
            max={50}
            step={0.1}
            format={fmtMs}
            onChange={(v) => up((m) => (m.gate.attackMs = v))}
          />
          <Slider
            label={t('adv.hold')}
            value={mic.gate.holdMs}
            min={0}
            max={500}
            step={5}
            format={fmtMs}
            onChange={(v) => up((m) => (m.gate.holdMs = v))}
          />
          <Slider
            label={t('adv.release')}
            value={mic.gate.releaseMs}
            min={10}
            max={1000}
            step={5}
            format={fmtMs}
            onChange={(v) => up((m) => (m.gate.releaseMs = v))}
          />
        </Grid>
      </Collapsible>

      <Collapsible
        title={t('adv.expander')}
        icon={<Activity className="size-4" />}
        right={toggle(t('adv.expander'), mic.expander.enabled, (v) => up((m) => (m.expander.enabled = v)))}
      >
        <Grid>
          <Slider
            label={t('adv.threshold')}
            value={mic.expander.thresholdDb}
            min={-90}
            max={-10}
            step={1}
            format={(v) => fmtDb(v, 0)}
            onChange={(v) => up((m) => (m.expander.thresholdDb = v))}
          />
          <Slider
            label={t('adv.ratio')}
            value={mic.expander.ratio}
            min={1}
            max={8}
            step={0.1}
            format={(v) => `1:${v.toFixed(1)}`}
            onChange={(v) => up((m) => (m.expander.ratio = v))}
          />
          <Slider
            label={t('adv.range')}
            value={mic.expander.rangeDb}
            min={-60}
            max={0}
            step={1}
            format={(v) => fmtDb(v, 0)}
            onChange={(v) => up((m) => (m.expander.rangeDb = v))}
          />
        </Grid>
      </Collapsible>

      <Collapsible
        title={t('adv.agc')}
        icon={<Gauge className="size-4" />}
        right={
          <div className="flex items-center gap-3">
            {mic.agc.enabled && (
              <Badge tone="info">
                <bdi dir="ltr">{fmtDb(f.agcGainDb)}</bdi>
              </Badge>
            )}
            {toggle(t('adv.agc'), mic.agc.enabled, (v) => up((m) => (m.agc.enabled = v)))}
          </div>
        }
      >
        <Grid>
          <Slider
            label={t('adv.target')}
            value={mic.agc.targetDb}
            min={-40}
            max={-6}
            step={1}
            format={(v) => fmtDb(v, 0)}
            onChange={(v) => up((m) => (m.agc.targetDb = v))}
          />
          <Slider
            label={t('adv.maxGain')}
            value={mic.agc.maxGainDb}
            min={0}
            max={30}
            step={1}
            format={(v) => fmtDb(v, 0)}
            onChange={(v) => up((m) => (m.agc.maxGainDb = v))}
          />
        </Grid>
      </Collapsible>

      <Collapsible
        title={t('adv.eq')}
        icon={<AudioWaveform className="size-4" />}
        right={toggle(t('adv.eq'), mic.eq.enabled, (v) => up((m) => (m.eq.enabled = v)))}
      >
        <div className="grid grid-cols-5 gap-4">
          {mic.eq.bands.map((g, i) => (
            <Slider
              key={i}
              label={<bdi dir="ltr">{MIC_EQ_LABELS[i]}</bdi>}
              value={g}
              min={-12}
              max={12}
              step={0.5}
              center={0}
              format={(v) => fmtDb(v, 1)}
              onChange={(v) => up((m) => (m.eq.bands[i] = v))}
            />
          ))}
        </div>
      </Collapsible>

      <Collapsible
        title={t('adv.deesser')}
        icon={<Ear className="size-4" />}
        right={toggle(t('adv.deesser'), mic.deesser.enabled, (v) => up((m) => (m.deesser.enabled = v)))}
      >
        <Grid>
          <Slider
            label={t('adv.frequency')}
            value={mic.deesser.freqHz}
            min={3000}
            max={12000}
            step={100}
            format={fmtHz}
            onChange={(v) => up((m) => (m.deesser.freqHz = v))}
          />
          <Slider
            label={t('adv.threshold')}
            value={mic.deesser.thresholdDb}
            min={-60}
            max={0}
            step={1}
            format={(v) => fmtDb(v, 0)}
            onChange={(v) => up((m) => (m.deesser.thresholdDb = v))}
          />
          <Slider
            label={t('adv.maxReduction')}
            value={mic.deesser.maxReductionDb}
            min={-24}
            max={0}
            step={1}
            format={(v) => fmtDb(v, 0)}
            onChange={(v) => up((m) => (m.deesser.maxReductionDb = v))}
          />
        </Grid>
      </Collapsible>

      <Collapsible
        title={t('adv.compressor')}
        icon={<Zap className="size-4" />}
        right={
          <div className="flex items-center gap-3">
            {mic.compressor.enabled && (
              <Badge tone="brand">
                {t('adv.gr')} <bdi dir="ltr">{fmtDb(f.compressorGrDb)}</bdi>
              </Badge>
            )}
            {toggle(t('adv.compressor'), mic.compressor.enabled, (v) =>
              up((m) => (m.compressor.enabled = v)),
            )}
          </div>
        }
      >
        <Grid>
          <Slider
            label={t('adv.threshold')}
            value={mic.compressor.thresholdDb}
            min={-60}
            max={0}
            step={1}
            format={(v) => fmtDb(v, 0)}
            onChange={(v) => up((m) => (m.compressor.thresholdDb = v))}
          />
          <Slider
            label={t('adv.ratio')}
            value={mic.compressor.ratio}
            min={1}
            max={20}
            step={0.1}
            format={(v) => `${v.toFixed(1)}:1`}
            onChange={(v) => up((m) => (m.compressor.ratio = v))}
          />
          <Slider
            label={t('adv.knee')}
            value={mic.compressor.kneeDb}
            min={0}
            max={24}
            step={0.5}
            format={(v) => fmtDb(v, 1)}
            onChange={(v) => up((m) => (m.compressor.kneeDb = v))}
          />
          <Slider
            label={t('adv.makeup')}
            value={mic.compressor.makeupDb}
            min={-12}
            max={24}
            step={0.5}
            center={0}
            format={(v) => fmtDb(v, 1)}
            onChange={(v) => up((m) => (m.compressor.makeupDb = v))}
          />
          <Slider
            label={t('adv.attack')}
            value={mic.compressor.attackMs}
            min={0.1}
            max={100}
            step={0.1}
            format={fmtMs}
            onChange={(v) => up((m) => (m.compressor.attackMs = v))}
          />
          <Slider
            label={t('adv.release')}
            value={mic.compressor.releaseMs}
            min={10}
            max={1000}
            step={5}
            format={fmtMs}
            onChange={(v) => up((m) => (m.compressor.releaseMs = v))}
          />
        </Grid>
      </Collapsible>

      <Collapsible
        title={t('adv.limiter')}
        icon={<ShieldCheck className="size-4" />}
        right={
          <div className="flex items-center gap-3">
            {mic.limiter.enabled && f.limiterGrDb < -0.1 && (
              <Badge tone="warning">
                <bdi dir="ltr">{fmtDb(f.limiterGrDb)}</bdi>
              </Badge>
            )}
            {toggle(t('adv.limiter'), mic.limiter.enabled, (v) => up((m) => (m.limiter.enabled = v)))}
          </div>
        }
      >
        <Grid>
          <Slider
            label={t('adv.ceiling')}
            value={mic.limiter.ceilingDb}
            min={-12}
            max={0}
            step={0.1}
            format={(v) => fmtDb(v, 1)}
            onChange={(v) => up((m) => (m.limiter.ceilingDb = v))}
          />
        </Grid>
      </Collapsible>
    </div>
  );
}
