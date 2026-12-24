# Audio in and out

[Product map](README.md) · [Record in the live chat](../runtime/chat.md#record-and-play-sound) · [Confinement](isolation.md)

The first version records the microphone in both live clients, plays the
recording and plays a test tone, all on this computer. [The recorder](../tui/native/audio.spec)
holds the state and the rules. [The adapter](../runtime/src/native/audio.rs)
starts `pw-record` or `pw-play` for each stream.

## Why the PipeWire tools and not a crate

They add no dependency, convert every device to mono 16 kHz themselves, and
take a device by name without falling back to another. `cpal` would link
ALSA by default, and this side would convert the rate. The price comes
later: Linux with PipeWire only, a process per stream, causes of a failure
as text only, no message when a device is plugged in, no echo cancelling,
and no word about sound that is lost when a tool gets no CPU in time.
Another system, or a talk in both directions, needs a native stream. Only
the adapter changes then.

## What speech to text gets

Mono, 16 kHz, signed 16 bit little endian, at most 2 minutes, with its
length and peak level. That is `pcm_s16le` in the `AudioFormat` of the
`inference` repository, whose stream model already has a transcript as
hypothesis, revision and commit. Live text needs the samples while they
arrive. The adapter holds them, and nothing reads them yet.

## Options for speech to text

- **A ready model on this machine.** Audio stays here. [whisper.cpp](https://github.com/ggml-org/whisper.cpp)
  (MIT) reads this format, runs on a CPU or a GPU and lists models from 75 MiB
  (about 273 MB in memory) to 2.9 GiB (3.9 GB). Open: speed on this machine
  and errors on German, English and code words.
- **A hosted model.** Nothing to install and a price per use. The voice leaves
  the machine, so it needs consent, a retention rule and the `speech` route.
- **A model of our own.** It could learn our names and commands. It needs
  consented recordings with text, training and a test set. [LibriSpeech](https://www.openslr.org/12)
  has about 1,000 hours of read English at 16 kHz (CC BY 4.0), which is
  neither German nor dictated code. Adapting a ready model needs less data
  than starting from nothing. How much is open.

No option is recommended yet, since nothing here was measured. All three
start with the same step: a small set of consented recordings with their
correct text, to compare word errors and delay.

## What the host and the runtime lack

The first version, recording and playing on this computer, needs none of
this. The grant, the consent, the `speech` route and the price are the
owner's decisions, and nobody builds them before.

`entaxis-host` has no sound device. `Media` controls RTP that never reaches
the program, and `Exec` waits for the end of a program, so nothing could stop
`pw-record` or show a level. A lost device is an answer, not a refusal.

| The host lacks | The client uses today |
|---|---|
| `audio_devices` | `pw-dump` |
| `audio_open(direction, device, rate)` | a child process per stream, `pw-record` or `pw-play` |
| `audio_try_read`, samples as `bytes` | the pipe of `pw-record`, in steps of 40 ms |
| `audio_try_write` | the pipe of `pw-play` |
| `audio_close` | the end of the child process |
| the source `audio:<stream>` for `wait` | its own event loop |
| a grant with inputs, outputs, rates and `maxMs`, closed by default | its own rules and the limit of 2 minutes |
| consent for each opening, through a trusted client | Ctrl+R or the click on `Record`, and the row on the page |
| records with the sound masked | none, since the recorder is in no durable run |
| new versions of ABI, protocol and bindings, with a provider | none |

| The runtime lacks | The client uses today |
|---|---|
| the recorder on that contract | the recorder on the adapter |
| a route `speech` in the model gateway | none, the gateway relays text only |
| a limit and a price per second of audio | the 2 minutes, at no cost |
| the transcript as a draft that the user reads and sends | none |
| no audio tool for the agent, for good | no such tool, and [a test](../runtime/src/native/walls.rs) that its programs reach no sound device |
