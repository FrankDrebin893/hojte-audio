using System.IO;
using NAudio.CoreAudioApi;
using NAudio.Wave;
using PianoMidiVisualizationApp.Audio.Sfz;

namespace PianoMidiVisualizationApp.Audio;

public class AudioEngine : IAudioEngine
{
    private const int SampleRate = 44100;

    /// <summary>Requested WASAPI buffer in shared mode (was 50 ms); Windows raises it to the device's minimum.</summary>
    private const int WasapiLatencyMs = 20;

    /// <summary>Requested WASAPI buffer in the opt-in exclusive mode.</summary>
    private const int WasapiExclusiveLatencyMs = 10;

    private IWavePlayer? _outputDevice;
    private INotePlayer? _sampleProvider;
    private MasterMixSampleProvider? _mixer;
    private float _volume = 1.0f;
    private PianoVoicing _voicing = PianoVoicing.Natural;
    private VoicingSampleProvider? _voicer;

    public bool IsRunning { get; private set; }

    /// <summary>
    /// Created once and reused by every Initialize, so its tempo and on/off state survive a
    /// change of soundbank or output device.
    /// </summary>
    public MetronomeSampleProvider Metronome { get; } = new(SampleRate);

    /// <summary>Master volume. Applies to the synth and the metronome click alike.</summary>
    public float Volume
    {
        get => _volume;
        set
        {
            _volume = value;
            if (_mixer != null)
                _mixer.Volume = value;
        }
    }

    /// <summary>
    /// The tone laid over the soundbank. Applies to the synth only, never the metronome, and
    /// survives a change of soundbank or output device like the volume does.
    /// </summary>
    public PianoVoicing Voicing
    {
        get => _voicing;
        set
        {
            _voicing = value;
            if (_voicer != null)
                _voicer.Voicing = value;
        }
    }

    public IReadOnlyList<string> GetAsioDriverNames()
    {
        try
        {
            return AsioOut.GetDriverNames().ToList();
        }
        catch
        {
            return Array.Empty<string>();
        }
    }

    public IReadOnlyList<string> GetWasapiDeviceNames()
    {
        try
        {
            using var enumerator = new MMDeviceEnumerator();
            return enumerator
                .EnumerateAudioEndPoints(DataFlow.Render, DeviceState.Active)
                .Select(d => d.FriendlyName)
                .ToList();
        }
        catch
        {
            return Array.Empty<string>();
        }
    }

    public void Initialize(string driverName, bool useAsio, string soundFontPath, bool wasapiExclusive = false)
    {
        Stop();
        DisposeOutput();

        _sampleProvider = Path.GetExtension(soundFontPath).Equals(".sfz", StringComparison.OrdinalIgnoreCase)
            ? new SfzSampleProvider(soundFontPath, SampleRate)
            : new SoundFontSampleProvider(soundFontPath, SampleRate);
        _voicer = new VoicingSampleProvider(_sampleProvider) { Voicing = _voicing };
        _mixer = new MasterMixSampleProvider(_voicer, Metronome) { Volume = _volume };

        if (useAsio)
        {
            var asioOut = new AsioOut(driverName);
            asioOut.Init(_mixer);
            _outputDevice = asioOut;
        }
        else
        {
            var device = GetWasapiDevice(driverName);
            WasapiOut? wasapiOut = null;
            if (wasapiExclusive)
            {
                // Exclusive mode wants a format the device supports and many devices (Bluetooth
                // above all) refuse it: then carry on in shared mode.
                try
                {
                    wasapiOut = new WasapiOut(device, AudioClientShareMode.Exclusive, true, WasapiExclusiveLatencyMs);
                    wasapiOut.Init(_mixer);
                }
                catch
                {
                    wasapiOut?.Dispose();
                    wasapiOut = null;
                }
            }
            if (wasapiOut == null)
            {
                wasapiOut = new WasapiOut(device, AudioClientShareMode.Shared, true, WasapiLatencyMs);
                wasapiOut.Init(_mixer);
            }
            _outputDevice = wasapiOut;
        }
    }

    public void Start()
    {
        _outputDevice?.Play();
        IsRunning = true;
    }

    public void Stop()
    {
        if (_outputDevice != null)
        {
            _outputDevice.Stop();
            IsRunning = false;
        }
    }

    public void NoteOn(int channel, int note, int velocity)
    {
        _sampleProvider?.NoteOn(channel, note, velocity);
    }

    public void NoteOff(int channel, int note)
    {
        _sampleProvider?.NoteOff(channel, note);
    }

    public void SetSustainPedal(int channel, bool isDown)
    {
        _sampleProvider?.SetSustainPedal(channel, isDown);
    }

    private MMDevice? GetWasapiDevice(string friendlyName)
    {
        using var enumerator = new MMDeviceEnumerator();
        var devices = enumerator.EnumerateAudioEndPoints(DataFlow.Render, DeviceState.Active);
        // No silent fallback to the default output: it made the sound come out of another device.
        return devices.FirstOrDefault(d => d.FriendlyName == friendlyName)
               ?? throw new InvalidOperationException($"Output device \"{friendlyName}\" not found.");
    }

    private void DisposeOutput()
    {
        _outputDevice?.Dispose();
        _outputDevice = null;
        _sampleProvider = null;
        _voicer = null;
        _mixer = null;
    }

    public void Dispose()
    {
        Stop();
        DisposeOutput();
    }
}
