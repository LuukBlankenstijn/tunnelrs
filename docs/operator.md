# Operator

`tunnelrs-operator` is optional. It subscribes to the server's routes with a `watcher` key and
server-side applies one routing object per hostname for the cluster's ingress controller, pointing
at the server's Service. Without it, route hostnames at the server's listeners yourself.

- Objects are named after the hostname, labelled `app.kubernetes.io/managed-by=tunnelrs-operator`,
  and live in one namespace; the operator never touches other objects.
- An object stays while its route is offline and is deleted when the route is withdrawn, revoked,
  or offline for longer than `grace_secs`. The last time the route was live is kept in an
  annotation, so this survives operator restarts, and a server that comes back empty never causes a
  mass delete.
- Presets that can't apply (not allowed, wrong mode) are reported as Kubernetes events.

## Configuration file

```toml
key_path = "/etc/tunnelrs/key/key"
namespace = "tunnelrs"
grace_secs = 86400

[server]
id = "<server-id>"
addrs = ["tunnelrs.tunnelrs.svc.cluster.local:7842"]

[service]
name = "tunnelrs"
http_port = 8080
tls_port = 8443

[modes]
terminate = { template = "traefik-ingressroute" }
passthrough = { template = "traefik-ingressroutetcp" }

[presets.auth-authentik]
modes = ["terminate"]
match = { "k8s/auth" = "authentik" }
patch = { "spec.routes[*].middlewares" = [{ name = "authentik-forward-auth" }] }

[[policy]]
hosts = "*.internal.example.com"
force = ["auth-authentik"]
```

| Key | Meaning |
| --- | --- |
| `key_path` | Operator key; its ID goes in the server's `admin_keys` with role `watcher` |
| `namespace` | Where routing objects are created; also the namespace of `service` |
| `grace_secs` | Default 86400. How long an offline route keeps its object |
| `server` | As the connector's [`[server]`](connector.md#configuration-file); in-cluster, the Service address |
| `service` | The server's Service name and its `http` and `tls` ports |
| `modes.terminate`, `modes.passthrough` | Template per mode; at least one. A route of a mode without a template gets no object and a warning in the operator log |
| `templates.<name>` | Extra or overriding templates |
| `presets.<name>` | Named patches, see below |
| `policy` | Which presets may or must apply, see below |

## Templates

| Built-in | Kind | Mode |
| --- | --- | --- |
| `traefik-ingressroute` | `traefik.io/v1alpha1` `IngressRoute` on `websecure` | terminate |
| `traefik-ingressroutetcp` | `traefik.io/v1alpha1` `IngressRouteTCP` with TLS passthrough | passthrough |
| `ingress` | `networking.k8s.io/v1` `Ingress` | terminate |
| `gateway-tlsroute` | `gateway.networking.k8s.io/v1alpha2` `TLSRoute` | passthrough |

A custom template is the object without `metadata`; strings may use `${host}`, `${service}`,
`${port}` and `${name}`. For Traefik, `${traefik_host}` and `${traefik_sni}` expand to a complete
`Host` / `HostSNI` rule, or the regexp variant for a wildcard, and `${traefik_priority}` to a
priority that keeps wildcards below exact hostnames:

```toml
[templates.traefik-web]
apiVersion = "traefik.io/v1alpha1"
kind = "IngressRoute"
spec = { entryPoints = ["web"], routes = [{ match = "${traefik_host}", priority = "${traefik_priority}", kind = "Rule", services = [{ name = "${service}", port = "${port}" }] }] }
```

### Wildcard routes

- The built-in Traefik templates need Traefik v3 for wildcard routes.
- Traefik tries TCP routers before HTTP routers on one entry point, so a `passthrough` wildcard
  hides `terminate` hostnames below it. Give the two modes separate entry points, or don't mix them
  under one wildcard.
- A policy for a single hostname such as `hosts = "wiki.example.com"` does not govern the route
  `*.example.com`, even when that route serves `wiki.example.com`. Use `hosts = "*.example.com"` to
  force presets on it.

## Presets and policy

A preset sets values in the generated object. `patch` keys are dotted paths; `[*]` applies to every
array element, `[n]` to one. A preset applies when every `match` entry equals the route's `meta`
(an empty `match` never matches) or when a policy forces it, and only on the listed `modes`.
Presets reference existing objects such as a Middleware; the operator doesn't create them.

A policy governs a route when its `hosts` pattern matches and, if set, one of its `connectors`
serves the route. When any policy governs a route, meta-selected presets must be in some governing
policy's `allow`; `force` presets always apply. Routes no policy governs take any meta-selected
preset. Meta only chooses preset names, so connectors can't inject values into objects.

## Kubernetes

[`deploy/kubernetes/operator.yaml`](../deploy/kubernetes/operator.yaml) has the ServiceAccount, a
Role for the built-in kinds and events in `tunnelrs`, the ConfigMap and the Deployment. Before
applying it:

1. `tunnelrs-ctl id --key operator.key` creates the key and prints `OPERATOR_ID` for the server.
2. `kubectl -n tunnelrs create secret generic tunnelrs-operator-key --from-file=key=operator.key`.
3. Replace `SERVER_ID` in the ConfigMap, and adjust `[modes]` to your ingress controller.
