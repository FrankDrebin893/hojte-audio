using PianoMidiVisualizationApp.Services;
using Xunit;

public class BuildInfoTests
{
    [Fact]
    public void A_release_links_its_release_page()
    {
        var build = new BuildInfo("piano-v1.2.0", "0123abc", false);
        Assert.Equal("Release 1.2.0", build.Label);
        Assert.Equal(BuildInfo.RepositoryUrl + "/releases/tag/piano-v1.2.0", build.Url);
    }

    [Fact]
    public void Any_other_build_links_its_commit()
    {
        var build = new BuildInfo("", "0123abc", false);
        Assert.Equal("Commit 0123abc", build.Label);
        Assert.Equal(BuildInfo.RepositoryUrl + "/commit/0123abc", build.Url);
        Assert.Equal("Commit 0123abc + changes", (build with { Changed = true }).Label);
    }

    [Fact]
    public void A_build_without_git_has_no_link()
    {
        Assert.Equal("Development build", BuildInfo.Unknown.Label);
        Assert.Null(BuildInfo.Unknown.Url);
    }

    [Fact]
    public void Reads_what_the_project_file_records()
    {
        Assert.Equal(new BuildInfo("piano-v1.2.0", "0123abc", false), BuildInfo.Parse("piano-v1.2.0|0123abc|"));
        Assert.Equal(new BuildInfo("", "0123abc", true), BuildInfo.Parse("|0123abc|changed"));
        Assert.Equal(BuildInfo.Unknown, BuildInfo.Parse("||"));
        Assert.Equal(BuildInfo.Unknown, BuildInfo.Parse(null));
    }
}
