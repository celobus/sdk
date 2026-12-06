// A screen's and a dialog's param, and a state, that hold an entity id (Id<Thing>) are written as
// ref:<plugin>.<entity>, the plugin named as in a message's field.
using System.Text.Json.Nodes;
using Celobus.Sdk.Ui;
using U = Celobus.Sdk.Ui.Ui;

namespace Celobus.Sdk.Tests;

[Message] public sealed record RefThingParams(Id<Thing> Id);
[Message] public sealed record RefRenameParams(Id<Thing> Id, Id<Platform.User>? Owner);

public class UiRefParamsTests
{
    private static readonly ScreenKey<RefThingParams> ThingScreen = new("thing");
    private static readonly OverlayKey<RefRenameParams> Rename = new("rename");

    [Fact]
    public void AnEntityIdParamNamesItsPlugin()
    {
        var ui = new PluginUi().Screen(Screen.Build(ThingScreen, s =>
        {
            s.State("picked", new Id<Thing>("1"));
            s.Overlay(Overlay.Dialog(Rename, o =>
            {
                o.State("target", new Id<Thing>("1"));
                return U.Text("Rename");
            }));
            return U.Text("Thing");
        }));
        var d = JsonNode.Parse(Plugin.Create("shop").Version("1.0.0").Entity<Thing>().Ui(ui).DescriptorJson())!;
        var screen = d["ui"]!["screens"]![0]!;
        Assert.Equal("ref:shop.thing", screen["params"]![0]!["type"]!.GetValue<string>());
        Assert.Equal("ref:shop.thing", screen["state"]![0]!["type"]!.GetValue<string>());
        var dialog = screen["overlays"]![0]!;
        Assert.Equal("ref:shop.thing", dialog["params"]![0]!["type"]!.GetValue<string>());
        Assert.Equal("ref:platform.user", dialog["params"]![1]!["type"]!.GetValue<string>());
        Assert.Equal("ref:shop.thing", dialog["state"]![0]!["type"]!.GetValue<string>());
    }
}
