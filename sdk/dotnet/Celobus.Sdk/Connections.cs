// The credentials of the plugin's `api` connections (`ctx.Connection(name)`): what a call to the
// outside API sends, fresh.
namespace Celobus.Sdk;

/// <summary>
/// The credentials of a connection, fresh: the URL of the API and every header a call to it sends (the auth's
/// <c>Authorization</c>, the secret headers and the plain ones). Never log them: <see cref="ToString"/> shows the
/// header names only.
/// </summary>
/// <param name="Name">The connection as asked: <c>github</c>, or <c>jira.cloud</c> of a dependency.</param>
/// <param name="BaseUrl">The API's URL in effect (an owner's or admin's, else the declared one); empty: none set.</param>
/// <param name="Headers">The headers a call sends, by name.</param>
/// <param name="ExpiresAtMs">
/// When the headers stop being good, in unix milliseconds; 0: no expiry. Ask again before then, or after the API
/// answers 401.
/// </param>
public sealed record ConnectionAuth(string Name, string BaseUrl, IReadOnlyDictionary<string, string> Headers, long ExpiresAtMs)
{
    /// <summary>The header values are secrets: only their names are shown.</summary>
    public override string ToString() =>
        $"ConnectionAuth {{ Name = {Name}, BaseUrl = {BaseUrl}, Headers = [{string.Join(", ", Headers.Keys)}], ExpiresAtMs = {ExpiresAtMs} }}";
}
