using System.Reflection;

namespace PianoMidiVisualizationApp.Services;

/// <summary>
/// What this build was made from: a published release, or a commit of the repository. The project
/// file records it (its <c>HojtBuildInfo</c> target) and Settings shows it as a link.
/// </summary>
/// <param name="ReleaseTag">The tag a published release was built from, <c>piano-vX.Y.Z</c>; empty for any other build.</param>
/// <param name="Commit">The short hash of the commit it was built from; empty when git had none to give.</param>
/// <param name="Changed">Whether tracked files had changes that are not in that commit.</param>
public sealed record BuildInfo(string ReleaseTag, string Commit, bool Changed)
{
    public const string RepositoryUrl = "https://github.com/FrankDrebin893/hojte-audio";

    private const string TagPrefix = "piano-v";

    public static BuildInfo Unknown { get; } = new("", "", false);

    /// <summary>The line Settings shows.</summary>
    public string Label =>
        ReleaseTag.Length > 0 ? "Release " + (ReleaseTag.StartsWith(TagPrefix, StringComparison.Ordinal) ? ReleaseTag[TagPrefix.Length..] : ReleaseTag)
        : Commit.Length == 0 ? "Development build"
        : Changed ? $"Commit {Commit} + changes"
        : "Commit " + Commit;

    /// <summary>The release's or the commit's page on GitHub; null when the build knows neither.</summary>
    public string? Url =>
        ReleaseTag.Length > 0 ? $"{RepositoryUrl}/releases/tag/{ReleaseTag}"
        : Commit.Length > 0 ? $"{RepositoryUrl}/commit/{Commit}"
        : null;

    /// <summary>What the project file recorded in <paramref name="assembly"/>.</summary>
    public static BuildInfo Of(Assembly assembly)
    {
        string Value(string key) => assembly.GetCustomAttributes<AssemblyMetadataAttribute>()
            .FirstOrDefault(a => a.Key == key)?.Value?.Trim() ?? "";
        return new BuildInfo(Value("HojtReleaseTag"), Value("HojtCommit"), Value("HojtChanged").Length > 0);
    }
}
