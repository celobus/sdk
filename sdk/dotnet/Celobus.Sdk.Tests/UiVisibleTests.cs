// The builders of catalog 7 (`visible` on a screen, a navigation entry and a command): the JSON each one writes (the
// shape of crates/descriptor/src/ui.rs), written only when declared.
using System.Text.Json.Nodes;
using Celobus.Sdk.Ui;
using U = Celobus.Sdk.Ui.Ui;

namespace Celobus.Sdk.Tests;

[Message] public sealed record VisibleTasksParams(string? Owner);

public class UiVisibleTests
{
    private static readonly ScreenKey<VisibleTasksParams> Tasks = new("tasks");
    private static readonly Role Manager = new("manager");

    private static Screen TasksScreen() => Screen.Build(Tasks, _ => U.Stack());

    private static void Same(string expected, JsonNode? actual) =>
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse(expected), actual), actual?.ToJsonString());

    [Fact]
    public void AScreenIsVisibleByRoles()
    {
        var screen = TasksScreen().Visible(U.CallerHasRole(Manager, Role.WorkspaceAdmin).Eq(true));
        var ui = new PluginUi().Screen(screen).Build();
        Same("""{"eq":[{"role":["manager","workspace.admin"]},{"lit":true}]}""", ui["screens"]![0]!["visible"]);
    }

    [Fact]
    public void ANavigationEntryIsVisibleByRoles()
    {
        var ui = new PluginUi()
            .Nav(Nav.Group("Tasks")
                .Entry(Entry.To(Tasks, "All tasks").Visible(U.CallerHasRole(Manager).Eq(true)))
                .Entry(Entry.To(Tasks, "My tasks", a => a.Arg(p => p.Owner, "me"))))
            .Build();
        var entries = ui["nav"]![0]!["entries"]!;
        Same("""{"title":"All tasks","screen":"tasks","visible":{"eq":[{"role":["manager"]},{"lit":true}]}}""", entries[0]);
        Assert.False(entries[1]!.AsObject().ContainsKey("visible"));
    }

    [Fact]
    public void ACommandIsVisibleByRoles()
    {
        var ui = new PluginUi()
            .Command(Command.Navigate("all", "All tasks", Tasks)
                .Visible(U.CallerHasRole(Manager).Eq(true) | U.CallerHasRole(Role.WorkspaceAdmin).Eq(true)))
            .Build();
        Same("""
            {"or":[{"eq":[{"role":["manager"]},{"lit":true}]},{"eq":[{"role":["workspace.admin"]},{"lit":true}]}]}
            """, ui["commands"]![0]!["visible"]);
    }

    [Fact]
    public void RoleConditionsCombine()
    {
        var screen = TasksScreen().Visible(
            U.CallerHasRole(Manager).Ne(true) & !U.CallerHasRole(Role.WorkspaceAdmin).Eq(true));
        Same("""
            {"and":[{"ne":[{"role":["manager"]},{"lit":true}]},{"not":{"eq":[{"role":["workspace.admin"]},{"lit":true}]}}]}
            """, new PluginUi().Screen(screen).Build()["screens"]![0]!["visible"]);
    }

    [Fact]
    public void VisibleIsWrittenOnlyWhenDeclared()
    {
        var ui = new PluginUi()
            .Nav(Nav.Group("Tasks").Entry(Entry.To(Tasks, "Tasks")))
            .Command(Command.Navigate("all", "All tasks", Tasks))
            .Screen(TasksScreen())
            .Build();
        Assert.False(ui["nav"]![0]!["entries"]![0]!.AsObject().ContainsKey("visible"));
        Assert.False(ui["commands"]![0]!.AsObject().ContainsKey("visible"));
        Assert.False(ui["screens"]![0]!.AsObject().ContainsKey("visible"));
    }
}
