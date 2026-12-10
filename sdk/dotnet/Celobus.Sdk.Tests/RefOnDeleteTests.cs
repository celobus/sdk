namespace Celobus.Sdk.Tests;

/// <summary>A lead of the dependency <c>crm</c>, as <c>celobus plugin add crm --reads lead</c> generates it.</summary>
[Entity(Plugin = "crm", Key = KeyType.Uuid)]
public sealed partial record CrmLead(Id<CrmLead> Id, string Name);

[Entity] public sealed record Pitch(Id<Pitch> Id, string Name,
    [Ref(OnDelete = OnDelete.Cascade)] Id<CrmLead> LeadId,
    [Ref(OnDelete = OnDelete.SetNull)] Id<CrmLead>? ReferrerId,
    [Ref(OnDelete = OnDelete.NoAction)] Id<CrmLead>? WatcherId,
    Id<CrmLead>? SourceId);

[Entity] public sealed record KeptPitch(Id<KeptPitch> Id, [Ref(OnDelete = OnDelete.Keep)] Id<CrmLead> LeadId,
    [Ref(OnDelete = OnDelete.SetNull)] Id<CrmLead> RequiredId, [Ref(OnDelete = OnDelete.Cascade)] Id<Platform.Group>? TeamId);

/// <summary>
/// A ref to a dependency's entity has the <c>OnDelete</c> of a ref within the plugin, never <c>Keep</c>; a deletion
/// referring rows hold up comes back as 409 <c>conflict</c> naming them.
/// </summary>
public class RefOnDeleteTests
{
    private static readonly DependencyRead Lead = new("lead", [new ReadField("id", "ref:crm.lead"), new ReadField("name", "string")]);

    [Fact]
    public void ARefToADependencysEntityHasTheChoicesOfARefWithinThePlugin()
    {
        var ok = Plugin.Create("sales").Reads("crm", [Lead]).Entity<Pitch>();
        Assert.Empty(ok.Check());
        var json = System.Text.Json.Nodes.JsonNode.Parse(ok.DescriptorJson())!;
        var fields = json["entities"]![0]!["fields"]!.AsArray();
        Assert.Equal(new string?[] { "cascade", "set_null", "no_action", null },
            fields.Skip(2).Select(f => (string?)f!["on_delete"]).ToArray());

        var bad = Plugin.Create("sales").Reads("crm", [Lead]).Entity<KeptPitch>().Check().Select(e => $"{e.Code} {e.Path}");
        Assert.Equal([
            "E_REF_CROSS_ON_DELETE entities.kept_pitch.fields.lead_id.on_delete",
            "E_REF_ON_DELETE entities.kept_pitch.fields.required_id.on_delete",
            "E_REF_CROSS_ON_DELETE entities.kept_pitch.fields.team_id.on_delete",
        ], bad);
    }

    [Fact]
    public void AHeldDeletionSaysWhatHoldsIt()
    {
        var details = new V1.DbErrorDetails { HeldBy = "crm.deal", Count = new V1.RowCount { Live = 3, Deleted = 1 } };
        var e = Ctx.SyscallFailed("conflict: held", details);
        Assert.Equal((409, "conflict", "crm.deal"), (e.Status, e.Code, e.HeldBy));
        Assert.Equal((3L, 1L), e.HeldCount);
        Assert.Equal(3L, (long)e.Details!["count"]!["live"]!);
        var unread = Ctx.SyscallFailed("conflict: held", new V1.DbErrorDetails { HeldBy = "crm.deal" });
        Assert.Equal(("crm.deal", ((long, long)?)null), (unread.HeldBy, unread.HeldCount));
        Assert.Null(PluginError.Conflict("x").HeldBy);
    }
}
