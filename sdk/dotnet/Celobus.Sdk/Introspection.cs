// Access introspection (`ctx.Access`): who holds a permission on one row of the plugin's own entity, and why; and
// whether one member does. The answer is exactly the people the entity's access rules admit: the members who read the
// row (or change it, or act on it) themselves, people and service accounts alike, an agent's account named as one.
//
//   AccessList who = await ctx.Access.Who<Project>(id, Perm.Read);
//   foreach (var p in who.People) ctx.Log.LogInformation("{Name}: {Why}", p.Name, string.Join("; ", p.Reasons.Select(r => r.Text)));
//   // a mention directory: the readers whose name contains "ann", at most 20
//   var some = await ctx.Access.Who<Project>(id, Perm.Read, new WhoOptions { Search = "ann", Limit = 20 });
//   // who reads a masked field
//   var paid = await ctx.Access.Who<Project>(id, AccessPerm.Mask("Salary"));
//   // why one member may (or may not) edit it
//   AccessExplain why = await ctx.Access.Explain<Project>(id, Perm.Update, userId);
namespace Celobus.Sdk;

/// <summary>
/// What access introspection asks about: an operation (<c>Perm.Read</c>, <c>Perm.Update</c>, <c>Perm.Delete</c>), an
/// action the entity declares (<c>new Perm("edit")</c>), or who reads a masked field (<see cref="Mask"/>). A
/// <see cref="Perm"/> converts to it. <c>Perm.Create</c> is no permission on a row (400 <c>invalid</c>).
/// </summary>
public sealed record AccessPerm
{
    private AccessPerm(string name) => Name = name;

    /// <summary>As the platform names it: <c>read</c>, <c>update</c>, <c>delete</c>, the action's name, <c>mask:&lt;field&gt;</c>.</summary>
    public string Name { get; }

    /// <summary>
    /// Who reads the masked <paramref name="field"/> of the row: who reads the row and holds one of the mask's roles
    /// (a field without a mask: who reads the row). The field as the entity names it (<c>Salary</c> or
    /// <c>salary</c>).
    /// </summary>
    public static AccessPerm Mask(string field) => new($"mask:{Names.Snake(field)}");

    /// <summary>An operation or an action: <c>Perm.Read</c>, <c>new Perm("edit")</c>.</summary>
    public static implicit operator AccessPerm(Perm perm) => new(perm.Name);

    /// <inheritdoc cref="Name"/>
    public override string ToString() => Name;
}

/// <summary>The options of <see cref="AccessIntrospection.Who{T}"/>: a search over names and how many people to list.</summary>
public sealed record WhoOptions
{
    /// <summary>Only the people whose name contains this (case-insensitive); null or empty: everyone.</summary>
    public string? Search { get; init; }

    /// <summary>At most this many people (0: 100; at most 500); <see cref="AccessList.Total"/> still counts them all.</summary>
    public uint Limit { get; init; }
}

/// <summary>What a reason is.</summary>
public enum ReasonKind
{
    /// <summary>Every member (<c>authenticated</c>), or everyone (<c>public</c>).</summary>
    Everyone,
    /// <summary>A role of the plugin or of the workspace.</summary>
    Role,
    /// <summary>A relation of the row names them, or a group of theirs.</summary>
    Relation,
    /// <summary>Through a row the row refers to (<c>via</c>).</summary>
    Via,
    /// <summary>Through an action's grant (<c>holds</c>).</summary>
    Holds,
    /// <summary>A workspace admin, standing in for a role that is not strict.</summary>
    Admin,
}

/// <summary>What kind of account a holder is.</summary>
public enum HolderKind
{
    /// <summary>A person.</summary>
    Person,
    /// <summary>A service account.</summary>
    Service,
    /// <summary>The account of a plugin's agent.</summary>
    Agent,
}

/// <summary>One reason a member holds a permission (or, in <see cref="AccessExplain"/> of one who does not, a grant they fail).</summary>
/// <param name="Text">For a person to read: <c>role crm.owner</c>, <c>leader_id → employee.oversee → supervisor</c>.</param>
/// <param name="Kind">What the reason is.</param>
/// <param name="Path">Through a <c>via</c>: each hop (<c>leader_id → employee.oversee</c>), then the reason on the last row; empty otherwise.</param>
public sealed record AccessReason(string Text, ReasonKind Kind, IReadOnlyList<string> Path);

/// <summary>A member who holds the permission, with why.</summary>
/// <param name="User">The member.</param>
/// <param name="Name">The member's display name.</param>
/// <param name="Kind">A person, a service account, or an agent's account.</param>
/// <param name="Agent"><c>&lt;plugin&gt;.&lt;agent&gt;</c> for an agent's account; null otherwise.</param>
/// <param name="Reasons">Why they hold it.</param>
public sealed record AccessHolder(Id<Platform.User> User, string Name, HolderKind Kind, string? Agent, IReadOnlyList<AccessReason> Reasons);

/// <summary>Who holds a permission: at most the limit, sorted by name, of <see cref="Total"/>.</summary>
/// <param name="People">The holders, sorted by name.</param>
/// <param name="Total">How many hold it (of those the search keeps).</param>
/// <param name="Truncated">More hold it than <see cref="People"/> lists.</param>
public sealed record AccessList(IReadOnlyList<AccessHolder> People, int Total, bool Truncated);

/// <summary>Whether one member holds a permission: why, or which grants they fail.</summary>
/// <param name="Allowed">Whether they hold it.</param>
/// <param name="Reasons">Allowed: the reasons they hold it; else the grants they fail.</param>
public sealed record AccessExplain(bool Allowed, IReadOnlyList<AccessReason> Reasons);

/// <summary>
/// Access introspection of the plugin's own entities (<c>ctx.Access</c>): who holds a permission on a row, and why
/// (<see cref="Who{T}"/>), and whether one member does (<see cref="Explain{T}"/>).
/// <para>
/// Who may ask: a caller who holds the same permission on the row (anyone else gets 404, as a read of a hidden row
/// does), a workspace admin about any row, and the system context (<c>ctx.AsSystem(..)</c>, within the plugin's
/// <c>authz:bypass</c> scope of the entity's <c>read</c>, recorded in the audit) about any row. Code with no caller and
/// no system context holds nothing. It sees committed rows only (never part of a transaction): ask about a row a
/// transaction creates after it commits. Errors: 400 <c>invalid</c> (an unknown action or field, <c>Perm.Create</c>, a
/// dependency's entity), 404 <c>not_found</c> (no such row, a deleted one, or one the caller does not hold the
/// permission on), 403 <c>capability_missing</c>, 503 <c>unavailable</c>.
/// </para>
/// </summary>
public sealed class AccessIntrospection
{
    private readonly Ctx _ctx;

    internal AccessIntrospection(Ctx ctx) => _ctx = ctx;

    /// <summary>
    /// Every active member who holds <paramref name="perm"/> on the row <paramref name="id"/>, sorted by name (at most
    /// 100, or <see cref="WhoOptions.Limit"/> up to 500), with why; <see cref="WhoOptions.Search"/> keeps the people
    /// whose name contains it.
    /// </summary>
    public async Task<AccessList> Who<T>(Id<T> id, AccessPerm perm, WhoOptions? options = null) where T : class
    {
        var entity = Own<T>();
        var r = await _ctx.Syscall(new V1.Syscall
        {
            AccessWho = new V1.AccessWho
            {
                RequestId = _ctx.Request.Id, Entity = entity, Id = id.Value, Perm = perm.Name,
                Search = options?.Search ?? "", Limit = options?.Limit ?? 0, AsSystem = _ctx.System,
            },
        });
        return ListOf(r.AccessList ?? throw new PluginError(500, "internal", "the platform answered access.who with something else"));
    }

    /// <summary>
    /// Whether the member <paramref name="user"/> holds <paramref name="perm"/> on the row <paramref name="id"/>: the
    /// reasons they hold it, or the grants they fail. A user who is no active member holds nothing.
    /// </summary>
    public async Task<AccessExplain> Explain<T>(Id<T> id, AccessPerm perm, Id<Platform.User> user) where T : class
    {
        var entity = Own<T>();
        var r = await _ctx.Syscall(new V1.Syscall
        {
            AccessWhy = new V1.AccessWhy
            {
                RequestId = _ctx.Request.Id, Entity = entity, Id = id.Value, Perm = perm.Name, UserId = user.Value,
                AsSystem = _ctx.System,
            },
        });
        var x = r.AccessExplanation ?? throw new PluginError(500, "internal", "the platform answered access.explain with something else");
        return new AccessExplain(x.Allowed, [.. x.Reasons.Select(ReasonOf)]);
    }

    /// <summary>The name of one of the plugin's own entities; a dependency's is refused (400 <c>invalid</c>).</summary>
    private static string Own<T>() where T : class
    {
        if (Schema.ForeignPlugin(typeof(T)) is { } plugin)
            throw PluginError.Invalid($"access introspection is of the plugin's own entities, not {plugin}'s {typeof(T).Name}");
        return Names.Snake(typeof(T).Name);
    }

    internal static AccessList ListOf(V1.AccessList l) => new(
        [.. l.People.Select(h => new AccessHolder(
            new Id<Platform.User>(h.UserId),
            h.Name,
            h.Kind switch
            {
                V1.AccessHolder.Types.Kind.Service => HolderKind.Service,
                V1.AccessHolder.Types.Kind.Agent => HolderKind.Agent,
                _ => HolderKind.Person,
            },
            h.Agent.Length > 0 ? h.Agent : null,
            [.. h.Reasons.Select(ReasonOf)]))],
        (int)l.Total,
        l.Truncated);

    private static AccessReason ReasonOf(V1.AccessReason r) => new(
        r.Text,
        r.Kind switch
        {
            V1.AccessReason.Types.Kind.Role => ReasonKind.Role,
            V1.AccessReason.Types.Kind.Relation => ReasonKind.Relation,
            V1.AccessReason.Types.Kind.Via => ReasonKind.Via,
            V1.AccessReason.Types.Kind.Holds => ReasonKind.Holds,
            V1.AccessReason.Types.Kind.Admin => ReasonKind.Admin,
            _ => ReasonKind.Everyone,
        },
        [.. r.Path]);
}
