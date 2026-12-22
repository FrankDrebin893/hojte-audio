namespace PianoMidiVisualizationApp.Audio;

/// <summary>Turns what a driver says when it won't open into something a player can act on.</summary>
public static class AudioStartError
{
    /// <summary>
    /// An ASIO driver serves one program at a time, so "Cannot open" (the Focusrite driver adds
    /// error code 0x54f, Windows' generic internal error) almost always means another program
    /// has it. Returns null for any other failure, which keeps its own text.
    /// </summary>
    public static string? InUseMessage(string driver, bool useAsio, string message)
    {
        if (!useAsio) return null;
        bool cannotOpen = message.Contains("Cannot open", StringComparison.OrdinalIgnoreCase)
                          || message.Contains("0x54f", StringComparison.OrdinalIgnoreCase);
        return cannotOpen
            ? $"{driver} is probably in use by another program (a DAW, a standalone plugin or a second copy of this app). Close it, then start audio again."
            : null;
    }
}
