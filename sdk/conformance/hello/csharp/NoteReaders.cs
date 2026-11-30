using Celobus.Sdk;

namespace Hello;

[Message] public sealed partial record NoteReadersRequest(Id<Note> Id);

// Names: the readers' names, sorted (at most 100). Total: how many read it in all
[Message] public sealed partial record NoteReadersReply(IReadOnlyList<string> Names, int Total);

/// <summary>Who reads a note: the names of the members its read rule admits, and how many they are (access introspection).</summary>
public sealed class NoteReaders : Endpoint<NoteReadersRequest, NoteReadersReply>
{
    public override void Configure(EndpointOptions e) => e.Describe("Lists who reads a note.").ReadOnly();

    public override async Task<NoteReadersReply> Handle(Ctx ctx, NoteReadersRequest req)
    {
        var who = await ctx.Access.Who<Note>(req.Id, Perm.Read);
        return new NoteReadersReply([.. who.People.Select(p => p.Name)], who.Total);
    }
}
