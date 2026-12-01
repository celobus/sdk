# Celobus.Sdk

The [Celobus](https://celobus.com) plugin SDK for .NET: a plugin's identity, endpoints, entities, screens, agents
and jobs declared in code, the descriptor it prints for `--describe`, and its session with the platform. .NET 10.
The package carries its analyzers: a query the SDK cannot translate is a build error (`CELOBUS060`).
It also declares `global using File = Celobus.Sdk.File;` in the project: `File` is a file field's type
(`ctx.Files` reads and writes its bytes) and the file system's is written `System.IO.File`.

```sh
dotnet add package Celobus.Sdk
```

```csharp
using Celobus.Sdk;

[Message] public sealed partial record HelloRequest(string Name);
[Message] public sealed partial record HelloReply(string Text);

public static class Roles
{
    public static readonly Role Clerk = new("clerk") { Title = "Order clerk" };
}

public sealed class Hello : Endpoint<HelloRequest, HelloReply>
{
    public override void Configure(EndpointOptions e) => e.Describe("Greets.").Roles(Roles.Clerk);

    public override Task<HelloReply> Handle(Ctx ctx, HelloRequest req) =>
        Task.FromResult(new HelloReply($"Hello, {req.Name}!"));
}
```

```csharp
// Program.cs: `--describe` prints the descriptor; otherwise it serves. The plugin's version is the assembly's.
await Plugin.Create("hello").Title("Hello").Role(Roles.Clerk).Endpoint<Hello>().Serve();
```

## Translations

A screen's text is English in code, with its key: `Ui.Text("orders.title", "Orders")`. Every other locale is a
file `locales/<tag>.yaml` next to the project file, registered with `.Locale("<tag>")` and read when the plugin
describes itself. Nested maps flatten to dotted keys, flat dotted keys are allowed too; a key with no value is not
translated yet. `en` is not registered: it is the text in code.

```yaml
# locales/es.yaml
orders:
  title: Pedidos
  shipped: "Pedido {number} enviado"
nav.orders: Todos los pedidos
```

```csharp
await Plugin.Create("orders").Title("Orders").Ui(OrdersUi.Build()).Locale("es").Serve();
```

The package embeds `locales/*.yaml` of the project (`<CelobusLocales>false</CelobusLocales>` leaves them out; the
project may embed them itself too); a project that references the SDK's sources instead of the package adds
`<EmbeddedResource Include="locales/*.yaml" />` itself. `.Locale("es", yaml)` takes the file's text instead.

## Texts your code builds

A text a handler builds (a caption, a notice, a notification's title, an error a person reads) is declared once as a
static field of type `Text` in the plugin's assembly: the SDK finds every one, so its English goes into the
descriptor's texts and its translations into `locales/<tag>.yaml` like a screen's. `ctx.Text` gives it in the
workspace's language (`ctx.Locale`, `en` when none is set), with plural forms of the language it is written in and
numbers in the workspace's format:

```csharp
public static class Texts
{
    public static readonly Text LeadsCaption =
        new("leads.caption", "{n, plural, one {# lead} other {# leads}} · oldest first");
}

var caption = ctx.Text(Texts.LeadsCaption, ("n", leads.Count));   // "4 leads · oldest first", "4 clientes · …"
```

`ctx.Text("leads.caption", ("n", 4))` takes a key of the catalogs instead. In a unit test,
`Ctx.Test("crm", "1.0.0").WithTexts(CrmPlugin.Define()).WithLocale("es")` reads the plugin's translations.

The SDKs for Rust and TypeScript and the plugin contract: <https://github.com/celobus/sdk>.

Source-available under the PolyForm Shield License 1.0.0 (`LICENSE`).
