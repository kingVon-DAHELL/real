"""Procedural audio for Bamboo Fist: all music, SFX and ambience are synthesised here from scratch
(no samples, no third-party recordings). The compositions are original and generated from seeded
pentatonic phrase grammars, so re-running the script reproduces the exact same files.

Instruments: plucked zither (Karplus-Strong), bamboo flute (additive + breath noise), bowed two-string
fiddle (band-limited saw + formant filter + vibrato), taiko / hand drums, gongs and temple bells
(inharmonic partials), pads, wood blocks. Reverb is a convolution with a synthetic decaying-noise IR.

Usage: python gen_audio.py <assets/audio dir> [--only name,name]
"""

import os
import sys
import time

import numpy as np
import soundfile as sf
from scipy.signal import butter, fftconvolve, lfilter, sosfilt

SR = 44100
TAU = 2 * np.pi


# ----------------------------------------------------------------------------------------- helpers
def n_of(sec):
    return int(round(sec * SR))


def midi_hz(m):
    return 440.0 * 2 ** ((m - 69) / 12.0)


def sos_lp(f, order=2):
    return butter(order, min(f, SR * 0.45) / (SR / 2), "low", output="sos")


def sos_hp(f, order=2):
    return butter(order, max(f, 10) / (SR / 2), "high", output="sos")


def sos_bp(lo, hi, order=2):
    return butter(order, [max(lo, 10) / (SR / 2), min(hi, SR * 0.45) / (SR / 2)], "band", output="sos")


def lp(x, f, order=2):
    return sosfilt(sos_lp(f, order), x)


def hp(x, f, order=2):
    return sosfilt(sos_hp(f, order), x)


def bp(x, lo, hi, order=2):
    return sosfilt(sos_bp(lo, hi, order), x)


def env_ar(n, a, r, curve=3.0):
    """Attack (linear) then exponential-ish release over the whole note."""
    e = np.ones(n)
    na = max(1, min(n, n_of(a)))
    e[:na] = np.linspace(0, 1, na)
    nr = max(1, min(n - na, n_of(r)))
    e[n - nr :] *= np.linspace(1, 0, nr) ** curve
    return e


def exp_decay(n, tau):
    return np.exp(-np.arange(n) / (tau * SR))


def pan_st(x, p):
    """Equal-power pan, p in -1..1."""
    a = (p + 1) * np.pi / 4
    return np.stack([x * np.cos(a), x * np.sin(a)], axis=1)


def add(buf, x, t):
    i = n_of(t)
    if i >= len(buf):
        return
    m = min(len(x), len(buf) - i)
    buf[i : i + m] += x[:m]


def normalize(x, peak=0.89):
    m = np.max(np.abs(x)) + 1e-9
    return x * (peak / m)


def soft_limit(x, drive=1.0):
    return np.tanh(x * drive) / np.tanh(drive)


def make_ir(sec, tau, seed, lp_start=9000, lp_end=2500):
    rng = np.random.default_rng(seed)
    n = n_of(sec)
    out = []
    for ch in range(2):
        nz = rng.standard_normal(n) * exp_decay(n, tau)
        # darker tail: blend a low-passed copy in over time
        dark = lp(nz, lp_end)
        bright = lp(nz, lp_start)
        w = np.linspace(0, 1, n) ** 0.6
        ir = bright * (1 - w) + dark * w
        ir[: n_of(0.012)] *= np.linspace(0, 1, n_of(0.012))  # pre-delay softness
        out.append(ir / np.sqrt(np.sum(ir**2)))
    return out


def reverb(st, ir, wet=0.3):
    """st: (n,2) stereo. Returns (n+len(ir)-1, 2)."""
    l = fftconvolve(st[:, 0], ir[0])
    r = fftconvolve(st[:, 1], ir[1])
    dry = np.zeros((len(l), 2))
    dry[: len(st)] = st
    return dry * (1 - wet * 0.5) + np.stack([l, r], axis=1) * wet


def loopify(full, length):
    """Wrap everything after `length` (reverb tails, ringing notes) back onto the start => seamless loop."""
    out = full[:length].copy()
    tail = full[length:]
    while len(tail) > 0:
        m = min(len(tail), length)
        out[:m] += tail[:m]
        tail = tail[m:]
    return out


def write_ogg(path, x, q=0.45):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    x = np.ascontiguousarray(np.clip(x, -1, 1).astype(np.float32))
    channels = 1 if x.ndim == 1 else x.shape[1]
    # libsndfile's Vorbis encoder can crash on very large single writes: stream it in blocks.
    with sf.SoundFile(path, "w", SR, channels, format="OGG", subtype="VORBIS", compression_level=1.0 - q) as f:
        for i in range(0, len(x), 8192):
            f.write(x[i : i + 8192])


# ----------------------------------------------------------------------------------------- instruments
def pluck(freq, dur, t60=2.5, bright=0.6, rng=None, pick=0.12):
    """Karplus-Strong plucked string (zither / lute-like)."""
    rng = rng or np.random.default_rng(0)
    n = n_of(dur)
    period = SR / freq
    N = max(2, int(round(period - 0.5)))
    g = 10 ** (-3.0 / (t60 * freq))
    exc_len = N
    exc = rng.uniform(-1, 1, exc_len)
    exc = lp(exc, 800 + bright * 9000, 1)
    # pick position comb: removes harmonics at the pluck node -> more "zither"
    d = max(1, int(N * pick))
    exc[d:] -= 0.6 * exc[:-d]
    x = np.zeros(n)
    x[:exc_len] = exc[: min(exc_len, n)]
    a = np.zeros(N + 2)
    a[0] = 1.0
    a[N] = -0.5 * g
    a[N + 1] = -0.5 * g
    y = lfilter([1.0], a, x)
    # body resonance + gentle attack click removal
    y = y + 0.25 * bp(y, freq * 0.9, freq * 3.5, 1)
    y *= env_ar(n, 0.002, min(0.25, dur * 0.3), 2)
    return y * 0.6


def flute(freq, dur, vib=0.006, breath=0.07, rng=None, slide_from=None):
    rng = rng or np.random.default_rng(1)
    n = n_of(dur)
    t = np.arange(n) / SR
    vib_amt = vib * np.clip(t / 0.35, 0, 1)
    f = freq * (1 + vib_amt * np.sin(TAU * 5.2 * t + rng.uniform(0, 6)))
    if slide_from:
        k = np.clip(t / 0.07, 0, 1)
        f = f * (slide_from / freq) ** (1 - k)
    ph = TAU * np.cumsum(f) / SR
    y = np.sin(ph) + 0.32 * np.sin(2 * ph + 0.3) + 0.12 * np.sin(3 * ph + 1.1) + 0.04 * np.sin(4 * ph)
    nz = bp(rng.standard_normal(n), freq * 1.2, min(freq * 6, 15000), 2) * breath * 3.0
    chiff = bp(rng.standard_normal(n), 1500, 7000, 2) * exp_decay(n, 0.03) * 0.25
    e = env_ar(n, 0.06, min(0.18, dur * 0.4), 1.5)
    swell = 1 + 0.12 * np.sin(TAU * 0.7 * t)
    return (y * swell + nz + chiff) * e * 0.35


def fiddle(freq, dur, vib=0.007, rng=None, slide_from=None):
    """Bowed two-string fiddle: band-limited saw through a nasal formant filter."""
    rng = rng or np.random.default_rng(2)
    n = n_of(dur)
    t = np.arange(n) / SR
    vib_amt = vib * np.clip((t - 0.12) / 0.3, 0, 1)
    f = freq * (1 + vib_amt * np.sin(TAU * 6.1 * t + rng.uniform(0, 6)))
    if slide_from:
        k = np.clip(t / 0.12, 0, 1)
        k = k * k * (3 - 2 * k)
        f = f * (slide_from / freq) ** (1 - k)
    ph = TAU * np.cumsum(f) / SR
    y = np.zeros(n)
    kmax = int(min(18, 11000 / freq))
    for k in range(1, kmax + 1):
        y += np.sin(k * ph) / k * (1.0 if k % 2 else 0.8)
    y = bp(y, 400, 5200, 1) * 0.7 + 0.6 * bp(y, 800, 1400, 2) + 0.4 * bp(y, 2400, 3400, 2)
    bow = bp(rng.standard_normal(n), 2000, 8000, 1) * 0.04
    e = env_ar(n, 0.1, min(0.2, dur * 0.4), 1.5)
    return (y + bow) * e * 0.33


def taiko(dur=0.9, pitch=62.0, hard=1.0, rng=None):
    rng = rng or np.random.default_rng(3)
    n = n_of(dur)
    t = np.arange(n) / SR
    f = pitch * (1 + 0.9 * hard * np.exp(-t / 0.035))
    ph = TAU * np.cumsum(f) / SR
    body = np.sin(ph) * exp_decay(n, 0.28 + 0.1 * hard) + 0.4 * np.sin(1.52 * ph) * exp_decay(n, 0.12)
    skin = lp(rng.standard_normal(n), 2200, 2) * exp_decay(n, 0.018) * 0.7 * hard
    return (body + skin) * 0.8


def hand_drum(dur=0.35, pitch=180.0, rng=None):
    rng = rng or np.random.default_rng(4)
    n = n_of(dur)
    t = np.arange(n) / SR
    f = pitch * (1 + 0.5 * np.exp(-t / 0.015))
    y = np.sin(TAU * np.cumsum(f) / SR) * exp_decay(n, 0.08)
    y += bp(rng.standard_normal(n), 600, 4000, 2) * exp_decay(n, 0.012) * 0.6
    return y * 0.5


def woodblock(dur=0.15, freq=900.0, rng=None):
    rng = rng or np.random.default_rng(5)
    n = n_of(dur)
    t = np.arange(n) / SR
    y = np.sin(TAU * freq * t) * exp_decay(n, 0.03) + 0.5 * np.sin(TAU * freq * 2.7 * t) * exp_decay(n, 0.012)
    y += bp(rng.standard_normal(n), freq, freq * 4, 2) * exp_decay(n, 0.004) * 0.6
    return y * 0.45


def cymbal(dur=1.6, rng=None, dark=0.0):
    rng = rng or np.random.default_rng(6)
    n = n_of(dur)
    y = hp(rng.standard_normal(n), 3000 - dark * 2000, 2) * exp_decay(n, 0.45)
    y = y + 0.4 * bp(rng.standard_normal(n), 5000, 11000, 2) * exp_decay(n, 0.12)
    return y * 0.18


def gong(dur=6.0, f0=88.0, rng=None, bloom=1.0):
    rng = rng or np.random.default_rng(7)
    n = n_of(dur)
    t = np.arange(n) / SR
    ratios = [1.0, 1.47, 1.98, 2.43, 2.94, 3.6, 4.41, 5.33, 6.2, 7.1]
    y = np.zeros(n)
    for i, r in enumerate(ratios):
        f = f0 * r * (1 + rng.uniform(-0.01, 0.01))
        dec = 4.5 / (1 + i * 0.35)
        # higher partials bloom in (characteristic gong swell)
        sw = 1 - np.exp(-t / (0.05 + 0.25 * bloom * i / len(ratios)))
        wob = 1 + 0.002 * np.sin(TAU * rng.uniform(0.5, 2.5) * t)
        y += np.sin(TAU * f * t * wob + rng.uniform(0, 6)) * np.exp(-t / dec) * sw / (1 + i * 0.25)
    strike = lp(rng.standard_normal(n), 1500) * exp_decay(n, 0.02) * 0.6
    return (y * 0.35 + strike) * 0.8


def bell(freq, dur=4.0, rng=None, bright=1.0):
    """Struck bronze bell (inharmonic partials, Risset-style)."""
    rng = rng or np.random.default_rng(8)
    n = n_of(dur)
    t = np.arange(n) / SR
    parts = [(0.56, 1.0, 1.0), (0.92, 0.67, 0.9), (1.19, 1.0, 0.65), (1.71, 1.8, 0.55), (2.0, 2.67, 0.33), (2.74, 1.67, 0.29), (3.0, 1.46, 0.25), (3.76, 1.33, 0.2), (4.07, 1.33, 0.15)]
    y = np.zeros(n)
    for r, a, d in parts:
        f = freq * r
        if f > 16000:
            continue
        beat = 1 + 0.0015 * rng.uniform(-1, 1)
        y += a * np.sin(TAU * f * beat * t + rng.uniform(0, 6)) * np.exp(-t / (dur * d * 0.5)) * (bright if r > 2 else 1)
    y *= 1 - np.exp(-t / 0.002)
    return y * 0.12


def pad(freqs, dur, rng=None, bright=1600, att=1.5):
    rng = rng or np.random.default_rng(9)
    n = n_of(dur)
    t = np.arange(n) / SR
    y = np.zeros(n)
    for f in freqs:
        for det in (-0.004, 0.0, 0.004):
            ph = TAU * f * (1 + det) * t + rng.uniform(0, 6)
            y += np.sin(ph) + 0.3 * np.sin(2 * ph) + 0.12 * np.sin(3 * ph)
    y = lp(y, bright, 2)
    y *= env_ar(n, att, min(att * 1.2, dur * 0.5), 1.2) * (1 + 0.15 * np.sin(TAU * 0.13 * t))
    return y * 0.06


def low_horn(freq, dur, rng=None):
    """Dark brassy drone for the boss theme (filtered saw with a slow filter swell)."""
    rng = rng or np.random.default_rng(10)
    n = n_of(dur)
    t = np.arange(n) / SR
    ph = TAU * freq * t
    y = np.zeros(n)
    for k in range(1, 24):
        if freq * k > 9000:
            break
        y += np.sin(k * ph + 0.1 * k) / k
    cut = 300 + 1400 * np.clip(t / 0.25, 0, 1) * exp_decay(n, 1.2) + 250
    # time-varying LP approximated by blending two fixed filters
    a = lp(y, 500, 2)
    b = lp(y, 1900, 2)
    w = (cut - 550) / 1400
    y = a * (1 - w) + b * w
    return y * env_ar(n, 0.05, 0.25, 1.4) * 0.25


# ----------------------------------------------------------------------------------------- composition
MAJOR_PENT = [0, 2, 4, 7, 9]
MINOR_PENT = [0, 3, 5, 7, 10]


def deg_midi(root, scale, d):
    o, i = divmod(d, len(scale))
    return root + 12 * o + scale[i]


RHYTHMS_CALM = [
    [2, 1, 1],
    [1.5, 0.5, 2],
    [3, 1],
    [1, 1, 2],
    [2, 2],
    [0.5, 0.5, 1, 2],
    [4],
]
RHYTHMS_BUSY = [
    [0.5, 0.5, 0.5, 0.5, 1, 1],
    [1, 0.5, 0.5, 2],
    [0.75, 0.25, 0.5, 0.5, 2],
    [0.5, 0.5, 1, 0.5, 0.5, 1],
    [1, 1, 0.5, 0.5, 1],
    [0.25, 0.25, 0.5, 1, 2],
]


def make_motif(rng, rhythms, beats, start_deg, lo, hi, chord_deg):
    """One phrase: rhythm cells filling `beats`, a weighted random walk over scale degrees, ending on a chord tone."""
    notes = []
    t = 0.0
    d = start_deg
    while t < beats - 1e-6:
        cell = rhythms[rng.integers(len(rhythms))]
        for dur in cell:
            if t + dur > beats + 1e-6:
                dur = beats - t
            if dur <= 1e-6:
                break
            step = rng.choice([-2, -1, -1, 0, 1, 1, 2, 3, -3], p=[0.08, 0.22, 0.12, 0.08, 0.22, 0.12, 0.08, 0.04, 0.04])
            d = int(np.clip(d + step, lo, hi))
            notes.append([t, dur, d])
            t += dur
            if t >= beats - 1e-6:
                break
    # resolve the final note to a chord tone (chord = degrees c, c+2, c+4 in the pentatonic)
    tones = [chord_deg + k for k in (0, 2, 4, 5, 7, 9)]
    last = notes[-1][2]
    notes[-1][2] = min(tones, key=lambda x: abs(x - last))
    return notes


def vary(rng, motif, amount=0.3, lo=0, hi=14):
    out = []
    for t, dur, d in motif:
        if rng.random() < amount:
            d = int(np.clip(d + rng.choice([-1, 1, 2, -2]), lo, hi))
        out.append([t, dur, d])
    return out


class Song:
    def __init__(self, name, bpm, bars, root, scale, seed, beats_per_bar=4):
        self.name = name
        self.bpm = bpm
        self.bars = bars
        self.root = root
        self.scale = scale
        self.rng = np.random.default_rng(seed)
        self.bpb = beats_per_bar
        self.spb = 60.0 / bpm
        self.length = n_of(bars * beats_per_bar * self.spb)
        self.tail = n_of(7.0)
        self.buf = np.zeros((self.length + self.tail, 2))
        self.dry_only = np.zeros((self.length + self.tail, 2))

    def beat_t(self, bar, beat):
        return (bar * self.bpb + beat) * self.spb

    def place(self, x, t, p=0.0, gain=1.0, dry=False):
        st = pan_st(x * gain, p)
        tgt = self.dry_only if dry else self.buf
        i = n_of(t)
        if i >= len(tgt):
            return
        m = min(len(st), len(tgt) - i)
        tgt[i : i + m] += st[:m]

    def hz(self, d, octave=0):
        return midi_hz(deg_midi(self.root + 12 * octave, self.scale, d))

    def render(self, ir_sec=3.2, tau=0.9, wet=0.32, loop=True, master=0.88):
        ir = make_ir(ir_sec, tau, 99)
        wet_mix = reverb(self.buf, ir, wet)[: len(self.buf)]
        mix = wet_mix + self.dry_only
        mix = hp(mix.T, 35, 2).T
        if loop:
            mix = loopify(mix, self.length)
        else:
            nz = np.nonzero(np.max(np.abs(mix), axis=1) > 1e-4)[0]
            end = nz[-1] + 1 if len(nz) else len(mix)
            mix = mix[:end]
            mix[-n_of(0.3) :] *= np.linspace(1, 0, n_of(0.3))[:, None]
        mix = soft_limit(normalize(mix, 1.0) * 1.1, 1.2) * master
        return mix


def chord_prog(rng, bars, options):
    prog = []
    base = options[rng.integers(len(options))]
    while len(prog) < bars:
        prog.extend(base)
    return prog[:bars]


def lead_line(song, instr, bars_range, prog, rhythms, lo, hi, octave, gain, pan, slide=True, rest_prob=0.12):
    rng = song.rng
    b0, b1 = bars_range
    phrase_bars = 2
    motif_a = make_motif(rng, rhythms, phrase_bars * song.bpb, 5, lo, hi, prog[b0 % len(prog)])
    motif_b = make_motif(rng, rhythms, phrase_bars * song.bpb, 7, lo, hi, prog[(b0 + 2) % len(prog)])
    form = [motif_a, vary(rng, motif_a, 0.25, lo, hi), motif_b, vary(rng, motif_a, 0.4, lo, hi)]
    prev = None
    k = 0
    for bar in range(b0, b1, phrase_bars):
        m = form[k % len(form)]
        k += 1
        for t, dur, d in m:
            if rng.random() < rest_prob and dur <= 1:
                prev = None
                continue
            f = song.hz(d, octave)
            sec = dur * song.spb * 1.02
            x = instr(f, sec + 0.12, rng=rng, slide_from=prev if (slide and prev and rng.random() < 0.35) else None)
            song.place(x, song.beat_t(bar, t), pan, gain)
            prev = f


def arp(song, bars_range, prog, pattern, octave, gain, pan, t60=2.2, bright=0.55, step=0.5, accent=None):
    rng = song.rng
    for bar in range(*bars_range):
        c = prog[bar % len(prog)]
        for i, off in enumerate(pattern):
            if off is None:
                continue
            t = i * step
            if t >= song.bpb:
                break
            f = song.hz(c + off, octave)
            g = gain * (1.25 if accent and i in accent else 1.0) * rng.uniform(0.85, 1.05)
            x = pluck(f, t60 * 0.8 + 0.3, t60=t60, bright=bright, rng=rng)
            song.place(x, song.beat_t(bar, t) + rng.uniform(0, 0.008), pan + rng.uniform(-0.1, 0.1), g)


def pads(song, bars_range, prog, octave, gain, bars_per=2, bright=1500):
    for bar in range(bars_range[0], bars_range[1], bars_per):
        c = prog[bar % len(prog)]
        fs = [song.hz(c, octave), song.hz(c + 2, octave), song.hz(c + 4, octave)]
        dur = bars_per * song.bpb * song.spb + 1.2
        song.place(pad(fs, dur, rng=song.rng, bright=bright), song.beat_t(bar, 0), 0.0, gain)


def drum_pattern(song, bars_range, pattern, fn, gain, pan=0.0, swing=0.0, humanize=0.006):
    """pattern: string over 16 steps per bar: 'X' accent, 'x' normal, '.' rest."""
    rng = song.rng
    step = song.bpb / 16
    for bar in range(*bars_range):
        for i, c in enumerate(pattern):
            if c == ".":
                continue
            t = i * step + (swing * step if i % 2 else 0)
            g = gain * (1.0 if c == "X" else 0.55)
            song.place(fn(rng), song.beat_t(bar, t) + rng.uniform(0, humanize), pan, g)


# ----------------------------------------------------------------------------------------- the tracks
def track_menu():
    s = Song("menu", 68, 16, 62, MAJOR_PENT, 11)
    prog = [0, 3, 4, 2, 0, 3, 1, 4]
    pads(s, (0, 16), prog, -1, 1.0)
    arp(s, (0, 16), prog, [0, 2, 4, 7, 4, 2, 5, 4], -1, 0.5, -0.35, t60=3.0, bright=0.45)
    lead_line(s, flute, (4, 16), prog, RHYTHMS_CALM, 3, 12, 0, 0.7, 0.2)
    for bar in range(0, 16, 4):
        s.place(bell(s.hz(0, 0), 5.0, rng=s.rng), s.beat_t(bar, 0), 0.3, 0.6)
        s.place(taiko(1.2, 55, 0.4, rng=s.rng), s.beat_t(bar, 0), 0.0, 0.35)
    s.place(gong(8, 70, rng=s.rng), 0.0, 0.0, 0.35)
    return s.render(wet=0.38)


def track_explore():
    s = Song("explore", 86, 24, 55, MAJOR_PENT, 23)
    prog = [0, 2, 3, 0, 4, 3, 1, 0]
    pads(s, (0, 24), prog, 0, 0.8)
    arp(s, (0, 24), prog, [0, 4, 2, 4, 5, 4, 2, 4], 0, 0.42, -0.3, t60=1.8)
    lead_line(s, flute, (4, 16), prog, RHYTHMS_CALM, 4, 13, 1, 0.6, 0.25)
    lead_line(s, fiddle, (16, 24), prog, RHYTHMS_CALM, 2, 10, 0, 0.55, -0.15)
    drum_pattern(s, (8, 24), "x.......x...x...", lambda r: hand_drum(0.3, 160, r), 0.45, 0.15)
    drum_pattern(s, (8, 24), "....x.......x...", lambda r: woodblock(0.12, 1100, r), 0.25, -0.4)
    return s.render(wet=0.3)


def track_village():
    s = Song("village", 104, 24, 60, MAJOR_PENT, 37)
    prog = [0, 3, 0, 4, 0, 3, 1, 0]
    # bouncy plucked bass
    arp(s, (0, 24), prog, [0, None, 4, None, 0, None, 4, 2], -2, 0.6, 0.0, t60=0.6, bright=0.4)
    arp(s, (0, 24), prog, [None, 2, None, 4, None, 2, None, 5], -1, 0.35, 0.35, t60=0.9, bright=0.7)
    lead_line(s, flute, (4, 24), prog, RHYTHMS_BUSY, 4, 13, 1, 0.55, -0.2, rest_prob=0.18)
    drum_pattern(s, (0, 24), "X...x...X...x.x.", lambda r: hand_drum(0.25, 190, r), 0.5, 0.1, swing=0.12)
    drum_pattern(s, (4, 24), "..x...x...x...xx", lambda r: woodblock(0.1, 1300, r), 0.28, -0.45, swing=0.12)
    return s.render(wet=0.22)


def track_monastery():
    s = Song("monastery", 58, 16, 57, MINOR_PENT, 41)
    prog = [0, 0, 3, 2, 0, 4, 3, 0]
    # drone
    for bar in range(0, 16, 4):
        s.place(pad([s.hz(0, -2), s.hz(4, -2)], 4 * s.bpb * s.spb + 2.0, rng=s.rng, bright=700, att=3.0), s.beat_t(bar, 0), 0.0, 1.3)
    for bar in range(16):
        if bar % 2 == 0:
            s.place(bell(s.hz(prog[bar % 8], 0), 6.0, rng=s.rng, bright=0.7), s.beat_t(bar, 0), s.rng.uniform(-0.5, 0.5), 0.55)
        if bar % 4 == 2:
            s.place(bell(s.hz(prog[bar % 8] + 2, 1), 4.0, rng=s.rng), s.beat_t(bar, 2.5), 0.4, 0.25)
    lead_line(s, flute, (2, 16), prog, RHYTHMS_CALM, 3, 11, 0, 0.6, 0.1, rest_prob=0.25)
    arp(s, (8, 16), prog, [0, None, None, 4, None, None, 7, None], -1, 0.3, -0.4, t60=3.5, bright=0.35)
    s.place(gong(9, 62, rng=s.rng), 0.0, 0.0, 0.4)
    return s.render(ir_sec=4.5, tau=1.4, wet=0.45)


def track_combat():
    s = Song("combat", 136, 24, 52, MINOR_PENT, 53)
    prog = [0, 0, 3, 4, 0, 0, 5, 4]
    drum_pattern(s, (0, 24), "X..x..X.X..x.x..", lambda r: taiko(0.7, 58, 1.0, r), 0.9)
    drum_pattern(s, (0, 24), "....X.......X...", lambda r: taiko(0.4, 110, 0.8, r), 0.55, 0.2)
    drum_pattern(s, (4, 24), "x.x.x.x.x.x.x.xx", lambda r: hand_drum(0.15, 300, r), 0.25, -0.3)
    arp(s, (0, 24), prog, [0, 0, 7, 0, 5, 0, 4, 2, 0, 0, 7, 0, 5, 4, 2, 4], -1, 0.42, 0.3, t60=0.45, bright=0.8, step=0.25, accent=[0, 8])
    lead_line(s, fiddle, (4, 24), prog, RHYTHMS_BUSY, 3, 12, 0, 0.62, -0.1, rest_prob=0.08)
    for bar in range(0, 24, 8):
        s.place(cymbal(2.0, s.rng), s.beat_t(bar, 0), 0.25, 0.8)
    return s.render(wet=0.2)


def track_boss():
    s = Song("boss", 144, 32, 50, MINOR_PENT, 67)
    prog = [0, 0, 1, 0, 3, 2, 1, 4]
    drum_pattern(s, (0, 32), "X.xX..x.X.xX.xx.", lambda r: taiko(0.8, 48, 1.0, r), 1.0)
    drum_pattern(s, (0, 32), "....X.......X..x", lambda r: taiko(0.5, 95, 0.9, r), 0.6, -0.2)
    drum_pattern(s, (8, 32), "xxxxxxxxxxxxxxxx", lambda r: hand_drum(0.1, 340, r), 0.14, 0.35)
    for bar in range(0, 32, 2):
        c = prog[bar % 8]
        s.place(low_horn(s.hz(c, -2), 2 * s.bpb * s.spb, rng=s.rng), s.beat_t(bar, 0), 0.0, 0.9)
    arp(s, (8, 32), prog, [0, 7, 5, 7, 0, 7, 4, 7, 0, 7, 5, 7, 2, 4, 5, 7], -1, 0.3, 0.3, t60=0.4, bright=0.9, step=0.25)
    lead_line(s, fiddle, (8, 32), prog, RHYTHMS_BUSY, 2, 12, 0, 0.6, -0.15, rest_prob=0.05)
    for bar in range(0, 32, 8):
        s.place(gong(5, 75, rng=s.rng, bloom=0.4), s.beat_t(bar, 0), 0.0, 0.8)
        s.place(cymbal(2.5, s.rng, dark=0.5), s.beat_t(bar, 0), -0.3, 0.7)
    return s.render(wet=0.22)


def track_night():
    s = Song("night", 54, 12, 53, MAJOR_PENT, 79)
    prog = [0, 3, 2, 4, 0, 3, 1, 0]
    pads(s, (0, 12), prog, -1, 0.9, bright=900)
    rng = s.rng
    for bar in range(12):
        for k in range(rng.integers(1, 4)):
            t = rng.choice([0, 1, 1.5, 2, 3, 3.5])
            d = prog[bar % 8] + rng.choice([0, 2, 4, 5, 7])
            s.place(pluck(s.hz(d, 0), 4.0, t60=4.0, bright=0.35, rng=rng), s.beat_t(bar, t), rng.uniform(-0.6, 0.6), 0.4)
    lead_line(s, flute, (6, 12), prog, RHYTHMS_CALM, 3, 10, 0, 0.42, 0.2, rest_prob=0.35)
    return s.render(ir_sec=4.0, tau=1.3, wet=0.48)


def track_victory():
    s = Song("victory", 96, 6, 62, MAJOR_PENT, 83)
    s.place(gong(6, 80, rng=s.rng), 0.0, 0.0, 0.7)
    for i in range(12):
        s.place(taiko(0.5, 70, 0.6 + i * 0.03, rng=s.rng), s.beat_t(0, i * 0.25), 0.0, 0.3 + i * 0.04)
    motif = [(0, 0.5, 0), (0.5, 0.5, 2), (1, 0.5, 4), (1.5, 1.5, 5), (3, 0.5, 4), (3.5, 0.5, 5), (4, 1, 7), (5, 0.5, 9), (5.5, 0.5, 7), (6, 2, 10)]
    for t, dur, d in motif:
        s.place(flute(s.hz(d, 1), dur * s.spb + 0.2, rng=s.rng), s.beat_t(1, t), 0.2, 0.7)
        s.place(fiddle(s.hz(d, 0), dur * s.spb + 0.2, rng=s.rng), s.beat_t(1, t), -0.2, 0.45)
    for k in [0, 2, 4, 5, 7]:
        s.place(pluck(s.hz(k, 0), 4.0, t60=3.5, rng=s.rng), s.beat_t(3, k * 0.08), 0.0, 0.45)
    s.place(pad([s.hz(0, -1), s.hz(2, -1), s.hz(4, -1)], 6.0, rng=s.rng, att=0.5), s.beat_t(3, 0), 0.0, 1.5)
    s.place(taiko(1.4, 50, 1.0, rng=s.rng), s.beat_t(3, 0), 0.0, 0.9)
    s.place(cymbal(3.0, s.rng), s.beat_t(3, 0), 0.0, 0.8)
    return s.render(wet=0.35, loop=False)


MUSIC = {
    "menu": track_menu,
    "explore": track_explore,
    "village": track_village,
    "monastery": track_monastery,
    "combat": track_combat,
    "boss": track_boss,
    "night": track_night,
    "victory": track_victory,
}


# ----------------------------------------------------------------------------------------- sfx
def noise(n, rng):
    return rng.standard_normal(n)


def sweep_noise(dur, f0, f1, q_hz, rng, curve=1.0):
    """Band-passed noise with a moving centre frequency (approximated by crossfading filter banks)."""
    n = n_of(dur)
    x = noise(n, rng)
    bands = 10
    out = np.zeros(n)
    cs = np.geomspace(f0, f1, bands)
    tt = np.linspace(0, 1, n) ** curve
    for i, c in enumerate(cs):
        y = bp(x, c * 0.7, min(c * 1.4 + q_hz, 18000), 2)
        w = np.clip(1 - np.abs(tt * (bands - 1) - i), 0, 1)
        out += y * w
    return out


def whoosh(dur, f0, f1, rng, gain=1.0):
    n = n_of(dur)
    y = sweep_noise(dur, f0, f1, 300, rng)
    t = np.linspace(0, 1, n)
    e = np.sin(np.pi * np.clip(t, 0, 1)) ** 1.6
    return y * e * gain


def thump(dur, f0, f1, tau, rng=None):
    n = n_of(dur)
    t = np.arange(n) / SR
    f = f1 + (f0 - f1) * np.exp(-t / 0.03)
    return np.sin(TAU * np.cumsum(f) / SR) * exp_decay(n, tau)


def formant_voice(dur, f0_curve, formants, rng, rough=0.0, breath=0.05):
    """Glottal pulse train through formant band-passes. f0_curve: callable(t01)->Hz."""
    n = n_of(dur)
    t01 = np.linspace(0, 1, n)
    f = f0_curve(t01)
    if rough > 0:
        f = f * (1 + rough * 0.06 * np.sin(TAU * 31 * np.arange(n) / SR))
    ph = np.cumsum(f) / SR
    saw = 2 * (ph % 1.0) - 1
    src = saw + breath * noise(n, rng)
    if rough > 0:
        src *= 1 + rough * 0.5 * np.sin(TAU * 27 * np.arange(n) / SR)
    y = np.zeros(n)
    for fc, bw, g in formants:
        y += bp(src, fc - bw / 2, fc + bw / 2, 2) * g
    return y


def sfx_bank(rng):
    S = {}
    S["whoosh_light"] = whoosh(0.22, 500, 3500, rng, 1.0)
    S["whoosh_heavy"] = whoosh(0.42, 250, 2400, rng, 1.0) + 0.5 * lp(noise(n_of(0.42), rng), 300) * np.sin(np.linspace(0, np.pi, n_of(0.42)))
    n = n_of(0.35)
    S["hit_light"] = thump(0.35, 260, 110, 0.06) * 0.9 + bp(noise(n, rng), 1200, 6000) * exp_decay(n, 0.012) * 0.8 + lp(noise(n, rng), 900) * exp_decay(n, 0.04) * 0.5
    n = n_of(0.6)
    S["hit_heavy"] = thump(0.6, 200, 55, 0.14) * 1.2 + bp(noise(n, rng), 800, 5000) * exp_decay(n, 0.02) * 0.8 + lp(noise(n, rng), 500) * exp_decay(n, 0.09) * 0.7
    n = n_of(0.4)
    t = np.arange(n) / SR
    S["hit_wood"] = (np.sin(TAU * 420 * t) * exp_decay(n, 0.05) + 0.6 * np.sin(TAU * 1130 * t) * exp_decay(n, 0.02) + bp(noise(n, rng), 1500, 5000) * exp_decay(n, 0.006)) * 0.8
    n = n_of(0.5)
    t = np.arange(n) / SR
    S["block"] = thump(0.5, 160, 90, 0.05) * 0.7 + (np.sin(TAU * 1830 * t) + 0.7 * np.sin(TAU * 2710 * t)) * exp_decay(n, 0.09) * 0.25 + bp(noise(n, rng), 2000, 8000) * exp_decay(n, 0.01) * 0.6
    n = n_of(1.2)
    t = np.arange(n) / SR
    shing = np.zeros(n)
    shing[: n_of(0.3)] = sweep_noise(0.3, 9000, 3000, 500, rng) * exp_decay(n_of(0.3), 0.08) * 0.6
    S["parry"] = sum(np.sin(TAU * f * t) * exp_decay(n, d) * a for f, d, a in [(2300, 0.5, 0.5), (3470, 0.35, 0.4), (5120, 0.2, 0.3), (6900, 0.12, 0.2)]) + shing
    for name, lo, hi, tau in [("step_dirt", 200, 2500, 0.03), ("step_stone", 600, 6000, 0.018)]:
        n = n_of(0.16)
        S[name] = bp(noise(n, rng), lo, hi) * exp_decay(n, tau) + thump(0.16, 120, 70, 0.025) * 0.4
    n = n_of(0.5)
    S["land"] = thump(0.5, 140, 50, 0.09) + lp(noise(n, rng), 1500) * exp_decay(n, 0.08) * 0.6
    S["jump"] = whoosh(0.25, 300, 1600, rng, 0.6) + thump(0.25, 110, 70, 0.04) * 0.4
    S["dodge"] = whoosh(0.3, 900, 4000, rng, 0.9)
    n = n_of(1.3)
    t = np.arange(n) / SR
    f = 300 * 2 ** (2.2 * t / 1.3)
    sh = np.sin(TAU * np.cumsum(f) / SR) + 0.5 * np.sin(TAU * np.cumsum(f * 1.5) / SR) + 0.3 * np.sin(TAU * np.cumsum(f * 2.01) / SR)
    S["chi_charge"] = sh * env_ar(n, 0.8, 0.3) * 0.4 + sweep_noise(1.3, 800, 9000, 400, rng) * env_ar(n, 1.0, 0.25) * 0.4
    n = n_of(0.9)
    t = np.arange(n) / SR
    S["spin"] = whoosh(0.9, 400, 3000, rng, 1.0) * (0.6 + 0.4 * np.sin(TAU * 11 * t))
    n = n_of(2.2)
    t = np.arange(n) / SR
    S["blast"] = thump(2.2, 120, 35, 0.6) * 1.2 + lp(noise(n, rng), 800) * exp_decay(n, 0.35) * 0.9 + sum(np.sin(TAU * f * t) * exp_decay(n, 0.5) * 0.15 for f in (880, 1320, 1760))
    n = n_of(1.4)
    S["stomp"] = thump(1.4, 90, 32, 0.35) * 1.3 + lp(noise(n, rng), 400) * exp_decay(n, 0.4) * 0.8
    n = n_of(1.1)
    S["slam"] = thump(1.1, 150, 40, 0.25) * 1.2 + bp(noise(n, rng), 400, 4000) * exp_decay(n, 0.05) * 0.8 + lp(noise(n, rng), 600) * exp_decay(n, 0.25) * 0.6
    S["drum"] = taiko(1.1, 85, 1.0, rng)
    S["howl"] = formant_voice(2.4, lambda u: 330 + 330 * np.sin(np.pi * np.clip(u * 1.2, 0, 1)) ** 0.7 * (1 - 0.3 * u) + 6 * np.sin(TAU * 5.5 * u * 2.4), [(500, 220, 1.0), (900, 260, 0.5), (2600, 500, 0.1)], rng, breath=0.12) * env_ar(n_of(2.4), 0.25, 0.8)
    S["roar"] = formant_voice(1.3, lambda u: 95 + 40 * np.sin(np.pi * u), [(650, 300, 1.0), (1150, 300, 0.7), (2500, 600, 0.25)], rng, rough=1.0, breath=0.4) * env_ar(n_of(1.3), 0.08, 0.5) + lp(noise(n_of(1.3), rng), 700) * env_ar(n_of(1.3), 0.1, 0.6) * 0.4
    S["throw"] = whoosh(0.18, 1200, 5000, rng, 0.7)
    n = n_of(0.3)
    t = np.arange(n) / SR
    S["knife_hit"] = (np.sin(TAU * 3100 * t) + 0.6 * np.sin(TAU * 4700 * t)) * exp_decay(n, 0.04) * 0.4 + thump(0.3, 220, 120, 0.03) * 0.6
    n = n_of(0.08)
    S["ui_move"] = woodblock(0.08, 1500, rng) * 0.8
    S["ui_select"] = pluck(midi_hz(79), 0.6, t60=0.8, bright=0.8, rng=rng) + 0.6 * pluck(midi_hz(86), 0.6, t60=0.7, bright=0.8, rng=rng)
    S["ui_back"] = pluck(midi_hz(67), 0.5, t60=0.6, bright=0.5, rng=rng)
    S["pickup"] = arpeggio([74, 79, 86], 0.06, 1.0, rng)
    S["lotus"] = arpeggio([81, 86, 88, 93], 0.07, 1.8, rng, use_bell=True)
    n = n_of(0.8)
    S["scroll"] = np.concatenate([sweep_noise(0.35, 1500, 6000, 1500, rng) * exp_decay(n_of(0.35), 0.1) * 0.5, np.zeros(n_of(0.45))]) + pad_len(arpeggio([62, 69, 74, 79], 0.05, 0.75, rng), n)
    S["quest_start"] = mixlen(gong(3.0, 110, rng=rng) * 0.6, arpeggio([62, 67, 69, 74], 0.11, 2.6, rng))
    S["quest_complete"] = arpeggio([62, 64, 66, 69, 71, 74, 78, 81], 0.07, 2.2, rng, use_bell=True)
    disc = np.zeros(n_of(2.4))
    for i, (m, d) in enumerate([(74, 0.25), (76, 0.25), (81, 0.9)]):
        add(disc, flute(midi_hz(m), d + 0.25, rng=rng), [0, 0.22, 0.44][i])
    add(disc, bell(midi_hz(86), 2.0, rng=rng) * 2.5, 0.44)
    S["discover"] = disc
    S["levelup"] = mixlen(arpeggio([62, 69, 74, 78, 81], 0.03, 2.0, rng), bell(midi_hz(74), 2.0, rng=rng) * 3)
    S["bell"] = bell(midi_hz(50), 7.0, rng=rng, bright=0.8) * 6
    S["gong"] = gong(6.0, 72, rng=rng)
    S["hurt"] = formant_voice(0.28, lambda u: 190 - 60 * u, [(600, 200, 1.0), (1100, 250, 0.6), (2500, 400, 0.15)], rng, breath=0.25) * env_ar(n_of(0.28), 0.01, 0.15)
    S["enemy_hurt"] = formant_voice(0.32, lambda u: 270 - 110 * u, [(700, 250, 1.0), (1250, 300, 0.6), (2600, 500, 0.2)], rng, rough=0.6, breath=0.3) * env_ar(n_of(0.32), 0.01, 0.18)
    n = n_of(1.2)
    t = np.arange(n) / SR
    S["ko"] = thump(1.2, 110, 40, 0.2) + np.sin(TAU * np.cumsum(500 * 2 ** (-2 * t)) / SR) * exp_decay(n, 0.35) * 0.3
    n = n_of(0.9)
    sp = lp(noise(n, rng), 3500) * exp_decay(n, 0.12)
    for k in range(7):
        bt = rng.uniform(0.05, 0.7)
        bf = rng.uniform(500, 1400)
        bn = n_of(0.05)
        tt = np.arange(bn) / SR
        add(sp, np.sin(TAU * np.cumsum(bf * (1 + 2 * tt / 0.05)) / SR) * exp_decay(bn, 0.012) * 0.3, bt)
    S["splash"] = sp
    n = n_of(0.5)
    t = np.arange(n) / SR
    S["telegraph"] = (np.sin(TAU * 1600 * t) + 0.5 * np.sin(TAU * 2400 * t)) * exp_decay(n, 0.12) * 0.45 + whoosh(0.5, 300, 1200, rng, 0.3)
    vowels = [
        [(730, 160, 1.0), (1090, 180, 0.6), (2440, 300, 0.2)],  # a
        [(530, 140, 1.0), (1840, 200, 0.5), (2480, 300, 0.2)],  # e
        [(400, 120, 1.0), (800, 160, 0.6), (2600, 300, 0.15)],  # o
        [(300, 100, 1.0), (2200, 220, 0.4), (3000, 300, 0.2)],  # i
        [(640, 160, 1.0), (1190, 180, 0.6), (2390, 300, 0.2)],  # u/ah
    ]
    for i, v in enumerate(vowels):
        f0 = [150, 120, 200, 110, 240][i]
        dur = 0.11
        S[f"voice_{i}"] = formant_voice(dur, lambda u, f0=f0: f0 * (1.05 - 0.12 * u), v, rng, breath=0.08) * env_ar(n_of(dur), 0.012, 0.05)
    return S


def pad_len(x, n):
    out = np.zeros(n)
    out[: min(n, len(x))] = x[:n]
    return out


def mixlen(a, b):
    n = max(len(a), len(b))
    return pad_len(a, n) + pad_len(b, n)


def arpeggio(midis, step, dur, rng, use_bell=False):
    out = np.zeros(n_of(dur + step * len(midis)))
    for i, m in enumerate(midis):
        x = bell(midi_hz(m), 1.5, rng=rng) * 4 if use_bell else pluck(midi_hz(m), 1.2, t60=1.0, bright=0.75, rng=rng)
        add(out, x, i * step)
    return out[: n_of(dur)]


# ----------------------------------------------------------------------------------------- ambience
def amb_wind(rng, dur=28.0):
    n = n_of(dur)
    t = np.arange(n) / SR
    base = lp(noise(n, rng), 900, 2)
    gust = 0.5 + 0.5 * np.sin(TAU * t / dur * 3 + 1) * np.sin(TAU * t / dur * 5 + 2)
    whistle = bp(noise(n, rng), 600, 800, 2) * (0.3 + 0.7 * np.clip(np.sin(TAU * t / dur * 2), 0, 1)) * 0.6
    l = base * (0.35 + 0.65 * gust) + whistle
    r = np.roll(l, n_of(0.03)) * 0.9 + lp(noise(n, rng), 700) * 0.15
    return np.stack([l, r], 1)


def amb_birds(rng, dur=30.0):
    n = n_of(dur)
    st = np.zeros((n, 2))
    st += np.stack([lp(noise(n, rng), 1200), lp(noise(n, rng), 1200)], 1) * 0.02
    for k in range(int(dur * 1.4)):
        t0 = rng.uniform(0, dur - 1.5)
        kind = rng.integers(3)
        notes = rng.integers(2, 7)
        f0 = rng.uniform(2200, 4200)
        p = rng.uniform(-0.9, 0.9)
        g = rng.uniform(0.15, 0.5)
        for j in range(notes):
            d = rng.uniform(0.05, 0.14)
            m = n_of(d)
            tt = np.linspace(0, 1, m)
            if kind == 0:
                f = f0 * (1 + 0.35 * np.sin(np.pi * tt))
            elif kind == 1:
                f = f0 * (1.4 - 0.6 * tt)
            else:
                f = f0 * (1 + 0.15 * np.sin(TAU * 30 * tt * d))
            y = np.sin(TAU * np.cumsum(f) / SR) * np.sin(np.pi * tt) ** 2
            seg = pan_st(y * g, p)
            i0 = n_of(t0 + j * (d + rng.uniform(0.02, 0.09)))
            if i0 + m < n:
                st[i0 : i0 + m] += seg
    return st


def amb_crickets(rng, dur=24.0):
    n = n_of(dur)
    st = np.zeros((n, 2))
    for c in range(6):
        f = rng.uniform(3800, 5200)
        rate = rng.uniform(14, 22)
        chirp_len = rng.uniform(0.25, 0.6)
        period = rng.uniform(0.8, 1.6)
        t = np.arange(n) / SR
        car = np.sin(TAU * f * t)
        pulses = (np.sin(TAU * rate * t) > 0.2).astype(float)
        gate = ((t + rng.uniform(0, period)) % period) < chirp_len
        y = car * pulses * gate * rng.uniform(0.05, 0.12)
        y = lp(y, 7000)
        st += pan_st(y, rng.uniform(-0.8, 0.8))
    st += np.stack([lp(noise(n, rng), 600), lp(noise(n, rng), 600)], 1) * 0.015
    return st


def amb_river(rng, dur=26.0):
    n = n_of(dur)
    t = np.arange(n) / SR
    l = bp(noise(n, rng), 200, 2500) * (0.7 + 0.3 * np.sin(TAU * 0.21 * t))
    r = bp(noise(n, rng), 200, 2500) * (0.7 + 0.3 * np.sin(TAU * 0.17 * t + 1))
    st = np.stack([l, r], 1) * 0.5
    for k in range(int(dur * 9)):
        t0 = rng.uniform(0, dur - 0.1)
        bn = n_of(rng.uniform(0.015, 0.05))
        tt = np.arange(bn) / SR
        bf = rng.uniform(400, 1600)
        y = np.sin(TAU * np.cumsum(bf * (1 + 3 * tt / (bn / SR))) / SR) * exp_decay(bn, bn / SR / 3) * rng.uniform(0.05, 0.2)
        i0 = n_of(t0)
        st[i0 : i0 + bn] += pan_st(y, rng.uniform(-0.8, 0.8))
    return st


def amb_village(rng, dur=30.0):
    n = n_of(dur)
    st = np.zeros((n, 2))
    # distant crowd murmur: many formant voices with syllabic gating, heavily low-passed
    for v in range(10):
        f0 = rng.uniform(110, 240)
        y = formant_voice(dur, lambda u, f0=f0: f0 * (1 + 0.08 * np.sin(TAU * u * dur * rng.uniform(0.2, 0.5))), [(rng.uniform(500, 800), 300, 1.0), (rng.uniform(1100, 1800), 400, 0.5)], rng, breath=0.2)
        t = np.arange(n) / SR
        syl = np.clip(np.sin(TAU * rng.uniform(3, 5) * t + rng.uniform(0, 6)), 0, 1) * (np.sin(TAU * rng.uniform(0.1, 0.3) * t + rng.uniform(0, 6)) > 0.1)
        st += pan_st(lp(y * syl, 1500) * 0.04, rng.uniform(-0.9, 0.9))
    # occasional wood knocks / chopping
    for k in range(int(dur / 2.5)):
        t0 = rng.uniform(0, dur - 0.3)
        add_st(st, pan_st(woodblock(0.15, rng.uniform(300, 600), rng) * 0.25, rng.uniform(-0.8, 0.8)), t0)
    return st


def amb_fire(rng, dur=20.0):
    n = n_of(dur)
    t = np.arange(n) / SR
    roar = lp(noise(n, rng), 500) * (0.6 + 0.4 * np.sin(TAU * 0.4 * t)) * 0.4
    st = np.stack([roar, np.roll(roar, 400)], 1)
    for k in range(int(dur * 14)):
        t0 = rng.uniform(0, dur - 0.05)
        bn = n_of(rng.uniform(0.002, 0.012))
        y = hp(noise(bn, rng), 1500) * exp_decay(bn, bn / SR / 2) * rng.uniform(0.1, 0.6)
        i0 = n_of(t0)
        st[i0 : i0 + bn] += pan_st(y, rng.uniform(-0.6, 0.6))
    return st


def add_st(buf, x, t):
    i = n_of(t)
    m = min(len(x), len(buf) - i)
    if m > 0:
        buf[i : i + m] += x[:m]


def loop_crossfade(st, fade=1.5):
    """Make a loop seamless: crossfade the last `fade` seconds into the start."""
    f = n_of(fade)
    out = st[:-f].copy()
    w = np.linspace(0, 1, f)[:, None]
    out[:f] = out[:f] * w + st[-f:] * (1 - w)
    return out


AMBIENT = {"wind": amb_wind, "birds": amb_birds, "crickets": amb_crickets, "river": amb_river, "village": amb_village, "fire": amb_fire}


# ----------------------------------------------------------------------------------------- main
def main():
    out = sys.argv[1] if len(sys.argv) > 1 else "assets/audio"
    only = None
    if "--only" in sys.argv:
        only = set(sys.argv[sys.argv.index("--only") + 1].split(","))
    t0 = time.time()
    rng = np.random.default_rng(2024)
    report = []
    for name, fn in MUSIC.items():
        if only and name not in only:
            continue
        x = fn()
        p = os.path.join(out, "music", f"{name}.ogg")
        write_ogg(p, x, q=0.5)
        report.append((p, len(x) / SR))
        print(f"music {name}: {len(x) / SR:.1f}s  ({time.time() - t0:.1f}s)", flush=True)
    if not only or "sfx" in only:
        bank = sfx_bank(rng)
        ir = make_ir(0.6, 0.12, 5)
        for name, x in bank.items():
            x = np.asarray(x, dtype=np.float64)
            # a touch of room so dry synthetic hits do not sound clinical
            wet = fftconvolve(x, ir[0])[: len(x) + n_of(0.2)]
            y = np.zeros(len(wet))
            y[: len(x)] = x
            y = y + wet * 0.12
            y = normalize(y, 0.9)
            fade = min(len(y) // 4, n_of(0.02))
            y[-fade:] *= np.linspace(1, 0, fade)
            p = os.path.join(out, "sfx", f"{name}.ogg")
            write_ogg(p, y, q=0.55)
            report.append((p, len(y) / SR))
        print(f"sfx: {len(bank)} files ({time.time() - t0:.1f}s)", flush=True)
    if not only or "ambient" in only:
        for name, fn in AMBIENT.items():
            st = fn(np.random.default_rng(1000 + list(AMBIENT).index(name)))
            st = loop_crossfade(st)
            st = normalize(st, 0.7)
            p = os.path.join(out, "ambient", f"{name}.ogg")
            write_ogg(p, st, q=0.4)
            report.append((p, len(st) / SR))
        print(f"ambient done ({time.time() - t0:.1f}s)", flush=True)
    total = sum(os.path.getsize(p) for p, _ in report)
    print(f"wrote {len(report)} files, {total / 1e6:.2f} MB in {time.time() - t0:.1f}s")


if __name__ == "__main__":
    main()
