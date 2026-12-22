using PianoMidiVisualizationApp.Audio;
using Xunit;

namespace UpdateCheckTests;

public class AudioStartErrorTests
{
    [Fact]
    public void Asio_cannot_open_says_check_the_interface_and_other_programs()
    {
        var text = AudioStartError.InUseMessage("Focusrite USB ASIO", true, "Cannot open Focusrite USB ASIO. (Error code: 0x54f)");
        Assert.NotNull(text);
        Assert.Contains("plugged in", text);
        Assert.Contains("no other program", text);
        Assert.Contains("Focusrite USB ASIO", text);
    }

    [Fact]
    public void Other_asio_errors_and_wasapi_keep_their_own_text()
    {
        Assert.Null(AudioStartError.InUseMessage("X", true, "Sample rate not supported"));
        Assert.Null(AudioStartError.InUseMessage("X", false, "Cannot open X"));
    }
}
