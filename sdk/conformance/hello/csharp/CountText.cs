using Celobus.Sdk;

namespace Hello;

[Message] public sealed partial record CountTextRequest(long Count);

[Message] public sealed partial record CountTextReply(string Text);

/// <summary>The count as a text in the workspace's language (<c>ctx.Text</c>).</summary>
public sealed class CountText : Endpoint<CountTextRequest, CountTextReply>
{
    // A text only a handler builds: its English goes into the descriptor's ui.texts.en, its Spanish is in
    // locales/es.yaml.
    public static readonly Text NotesCount = new("notes.count", "{count, plural, one {# note} other {# notes}}");

    public override void Configure(EndpointOptions e) =>
        e.Describe("Says a count in the workspace's language.").ReadOnly();

    public override Task<CountTextReply> Handle(Ctx ctx, CountTextRequest req) =>
        Task.FromResult(new CountTextReply(ctx.Text(NotesCount, ("count", req.Count))));
}
