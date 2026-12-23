namespace PianoMidiVisualizationApp.Audio;

/// <summary>Turns what a driver says when it won't open into something a player can act on.</summary>
public static class AudioStartError
{
    /// <summary>
    /// "Cannot open" (the Focusrite driver adds error code 0x54f, Windows' generic internal error)
    /// means the driver could not reach its hardware: the interface is unplugged or off, or an
    /// ASIO driver, which serves one program at a time, is held by another program. Returns null
    /// for any other failure, which keeps its own text.
    /// </summary>
    public static string? InUseMessage(string driver, bool useAsio, string message)
    {
        if (!useAsio) return null;
        bool cannotOpen = message.Contains("Cannot open", StringComparison.OrdinalIgnoreCase)
                          || message.Contains("0x54f", StringComparison.OrdinalIgnoreCase);
        return cannotOpen
            ? $"{driver} couldn't be opened. Check that the audio interface is plugged in and powered on, and that no other program (a DAW, a standalone plugin or a second copy of this app) is using it, then start audio again. Or switch to a WASAPI output in Settings."
            : null;
    }
}
