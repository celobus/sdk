//! Endpoints: a unary RPC of the plugin's service, named by its request message; raw endpoints: an HTTP handler
//! that takes the request as it came and answers an HTTP response.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use futures::future::BoxFuture;
use serde_json::Value;

use crate::ctx::Ctx;
use crate::error::Result;
use crate::http::{HttpRequest, HttpResponse};
use crate::identity::{Role, Scope};
use crate::message::{Message, Registry};

/// Who may call an endpoint: a signed-in user (default), a service, either, or anyone.
///
/// `Public`: anyone may call it. A caller who sends a token is still checked and seen as themselves; one who sends
/// none is the anonymous caller ([`crate::CallerKind::Anonymous`]), who has no user, roles, groups or scopes, reads
/// only what is granted `public`, and writes nothing unless the handler switches to `ctx.as_system(reason)`. A
/// public endpoint names no roles and no scopes, and a public typed endpoint's request has no file fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Auth {
    #[default]
    User,
    Service,
    Any,
    Public,
}

impl Auth {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Auth::User => "user",
            Auth::Service => "service",
            Auth::Any => "any",
            Auth::Public => "public",
        }
    }
}

/// Whether an `Idempotency-Key` is used: off (default), optional, required.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Idempotency {
    #[default]
    Off,
    Optional,
    Required,
}

impl Idempotency {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Idempotency::Off => "off",
            Idempotency::Optional => "optional",
            Idempotency::Required => "required",
        }
    }
}

pub(crate) type Handler =
    Arc<dyn Fn(Ctx, Value) -> BoxFuture<'static, Result<Value>> + Send + Sync>;

/// An endpoint: `Endpoint::new(handler)`, where the handler is `async fn(Ctx, XRequest) -> Result<Y>`.
/// Its name is the request message's name minus `Request` (`PlaceOrderRequest` → `PlaceOrder`).
///
/// Defaults: auth `user`, no roles (any member who passes the scopes), scopes `[write]`
/// (`.read_only()`: `[read]`), idempotency off, timeout 30 s.
#[derive(Clone)]
pub struct Endpoint {
    pub(crate) input: &'static str,
    pub(crate) output: &'static str,
    pub(crate) register: fn(&mut Registry),
    pub(crate) handler: Handler,
    pub(crate) description: String,
    pub(crate) roles: Vec<Role>,
    pub(crate) scopes: Option<Vec<Scope>>,
    pub(crate) read_only: bool,
    pub(crate) auth: Auth,
    pub(crate) idempotency: Idempotency,
    pub(crate) timeout: Duration,
    pub(crate) ui: bool,
    pub(crate) invalidates: Vec<crate::ui::Invalidation>,
}

fn register_pair<Req: Message, Resp: Message>(reg: &mut Registry) {
    Req::register(reg);
    Resp::register(reg);
}

impl Endpoint {
    pub fn new<Req, Resp, F, Fut>(handler: F) -> Self
    where
        Req: Message,
        Resp: Message,
        F: Fn(Ctx, Req) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Resp>> + Send + 'static,
    {
        let handler = Arc::new(handler);
        let handler: Handler = Arc::new(move |ctx: Ctx, body: Value| {
            let handler = handler.clone();
            Box::pin(async move {
                let req = Req::from_json(&body, "")?;
                let resp = handler(ctx, req).await?;
                Ok(resp.to_json())
            })
        });
        Self {
            input: Req::NAME,
            output: Resp::NAME,
            register: register_pair::<Req, Resp>,
            handler,
            description: String::new(),
            roles: Vec::new(),
            scopes: None,
            read_only: false,
            auth: Auth::User,
            idempotency: Idempotency::Off,
            timeout: Duration::from_secs(30),
            ui: false,
            invalidates: Vec::new(),
        }
    }

    /// Screens may call it: queries (when it is `.read_only()`) and actions. Other endpoints stay out of reach of a
    /// UI document.
    pub fn ui(mut self) -> Self {
        self.ui = true;
        self
    }

    /// After a 2xx answer the platform invalidates the topic (every key, or the key taken from the response:
    /// `ORDER.by(OrderKey::id, Order::id)`); open screens following it re-read.
    pub fn invalidates(mut self, t: impl Into<crate::ui::Invalidation>) -> Self {
        self.invalidates.push(t.into());
        self
    }

    /// Display text: what the endpoint does, for people and agents.
    pub fn describe(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    /// Any of these roles may call it: the plugin's own or `Role::WORKSPACE_*`.
    pub fn roles(mut self, roles: impl IntoIterator<Item = Role>) -> Self {
        self.roles = roles.into_iter().collect();
        self
    }

    /// The caller's token must carry all of these scopes (default `[write]`).
    pub fn scopes(mut self, scopes: impl IntoIterator<Item = Scope>) -> Self {
        self.scopes = Some(scopes.into_iter().collect());
        self
    }

    /// The endpoint only reads: its scope is `read` (unless `.scopes(..)` names others).
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    pub fn auth(mut self, auth: Auth) -> Self {
        self.auth = auth;
        self
    }

    pub fn idempotency(mut self, idempotency: Idempotency) -> Self {
        self.idempotency = idempotency;
        self
    }

    /// At most 600 s (default 30 s).
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// The endpoint's name, or `None` when the request type does not end in `Request`.
    pub fn name(&self) -> Option<&'static str> {
        self.input.strip_suffix("Request").filter(|n| !n.is_empty())
    }

    /// The scopes the descriptor names: none for a public endpoint.
    pub(crate) fn scope_names(&self) -> Vec<&'static str> {
        match &self.scopes {
            _ if self.auth == Auth::Public => vec![],
            Some(scopes) => scopes.iter().map(|s| s.name()).collect(),
            None if self.read_only => vec![Scope::READ.name()],
            None => vec![Scope::WRITE.name()],
        }
    }
}

/// An HTTP method a raw endpoint takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Method {
    Get,
    Head,
    Post,
    Put,
    Patch,
    Delete,
    Options,
}

impl Method {
    /// Every method, in the order the descriptor's check lists them.
    pub const ALL: [Method; 7] = [
        Method::Get,
        Method::Head,
        Method::Post,
        Method::Put,
        Method::Patch,
        Method::Delete,
        Method::Options,
    ];

    /// The upper-case name (`GET`).
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Head => "HEAD",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Patch => "PATCH",
            Method::Delete => "DELETE",
            Method::Options => "OPTIONS",
        }
    }

    /// The method named `name` (any case), or `None` for one a raw endpoint cannot take.
    pub fn parse(name: &str) -> Option<Method> {
        Method::ALL
            .into_iter()
            .find(|m| m.as_str().eq_ignore_ascii_case(name))
    }
}

impl std::fmt::Display for Method {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

pub(crate) type RawHandler =
    Arc<dyn Fn(Ctx, HttpRequest) -> BoxFuture<'static, Result<HttpResponse>> + Send + Sync>;

/// A raw endpoint: `Raw::new("PaymentHook", handler)`, where the handler is
/// `async fn(Ctx, HttpRequest) -> Result<HttpResponse>`. It takes the HTTP request as it came (method, URL, query,
/// headers, body bytes, the client's address) and answers an HTTP response: a webhook, a URL check that echoes a
/// challenge, a form that answers a redirect. Its URL has the same shape as a typed endpoint's
/// (`/<id>.v1.<Service>/<Name>`), with no path below it.
///
/// Defaults: auth `user`, methods `[POST]`, no roles, scopes `[write]` (none when public), timeout 30 s. An error the
/// handler returns is answered as a typed endpoint's error (status and a JSON `{code, message, details}`).
///
/// The headers it gets are lower-cased, without the caller's credentials (`authorization`, `cookie`), forwarding
/// headers or `x-celobus-*`. What it answers passes a guard: only content, caching, `location`, `retry-after`,
/// `www-authenticate`, `access-control-*` and `x-*` headers (not `x-celobus-*`) are kept, `set-cookie` and the rest
/// are dropped; `x-content-type-options: nosniff` is always set and a body that is not JSON is sandboxed
/// (`content-security-policy: sandbox`: an HTML page renders, its scripts do not run); a redirect goes to an
/// `https://` URL or a path on the same endpoint. A raw endpoint that takes `OPTIONS` answers its own CORS preflight.
#[derive(Clone)]
pub struct Raw {
    pub(crate) name: String,
    pub(crate) handler: RawHandler,
    pub(crate) description: String,
    pub(crate) roles: Vec<Role>,
    pub(crate) scopes: Option<Vec<Scope>>,
    pub(crate) auth: Auth,
    pub(crate) methods: Option<Vec<Method>>,
    pub(crate) timeout: Duration,
}

impl Raw {
    /// A raw endpoint named `name` (PascalCase: `PaymentHook`).
    pub fn new<F, Fut>(name: impl Into<String>, handler: F) -> Self
    where
        F: Fn(Ctx, HttpRequest) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<HttpResponse>> + Send + 'static,
    {
        let handler = Arc::new(handler);
        let handler: RawHandler = Arc::new(move |ctx: Ctx, req: HttpRequest| {
            let handler = handler.clone();
            Box::pin(async move { handler(ctx, req).await })
        });
        Self {
            name: name.into(),
            handler,
            description: String::new(),
            roles: Vec::new(),
            scopes: None,
            auth: Auth::User,
            methods: None,
            timeout: Duration::from_secs(30),
        }
    }

    /// Who may call it (default `user`); `Auth::Public` for a webhook or anything the internet calls.
    pub fn auth(mut self, auth: Auth) -> Self {
        self.auth = auth;
        self
    }

    /// The methods it takes (default `[POST]`); the platform answers any other with `405` and `Allow`, so the
    /// handler gets only these.
    pub fn methods(mut self, methods: impl IntoIterator<Item = Method>) -> Self {
        self.methods = Some(methods.into_iter().collect());
        self
    }

    /// Display text: what the endpoint does.
    pub fn describe(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    /// Any of these roles may call it: the plugin's own or `Role::WORKSPACE_*` (never on a public endpoint).
    pub fn roles(mut self, roles: impl IntoIterator<Item = Role>) -> Self {
        self.roles = roles.into_iter().collect();
        self
    }

    /// The caller's token must carry all of these scopes (default `[write]`; never on a public endpoint).
    pub fn scopes(mut self, scopes: impl IntoIterator<Item = Scope>) -> Self {
        self.scopes = Some(scopes.into_iter().collect());
        self
    }

    /// At most 600 s (default 30 s). A call without a token may be cut shorter by the platform (10 s by default).
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// The endpoint's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The methods it takes, each once, in the declared order (`[POST]` when none were declared).
    pub(crate) fn method_list(&self) -> Vec<Method> {
        let mut out: Vec<Method> = Vec::new();
        for m in self.methods.iter().flatten() {
            if !out.contains(m) {
                out.push(*m);
            }
        }
        if self.methods.is_none() {
            out.push(Method::Post);
        }
        out
    }

    /// The scopes the descriptor names: none for a public endpoint.
    pub(crate) fn scope_names(&self) -> Vec<&'static str> {
        match &self.scopes {
            _ if self.auth == Auth::Public => vec![],
            Some(scopes) => scopes.iter().map(|s| s.name()).collect(),
            None => vec![Scope::WRITE.name()],
        }
    }
}
