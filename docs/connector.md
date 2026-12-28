# Connector

`tunnelrs-connector` runs next to the backend. It dials the server, announces its exposures and
forwards every incoming stream to the matching backend over plain TCP. Backend addresses never
leave the machine. The quickstart is in the [README](../README.md#connect-a-client).

## What you need

| Value | Where it comes from |
| --- | --- |
| Server ID | The server operator; see [finding the server ID](server.md#find-the-server-id) |
| Relay URL and/or direct address | The server's `[iroh] relays` / `[iroh] bind`. At least one of the two, or the connector cannot reach the server |
| Hostnames | Whatever DNS points at the edge in front of the server |

## Configuration file

```toml
key_path = "/var/lib/tunnelrs-connector/key"

[server]
id = "5387b0ee57707157ac4b3107c339e88659913bc2cb32b90dd6f0a0bf9d764d62"
relays = ["https://relay.example.com:8443"]
addrs = ["tunnel.example.com:7842"]

[[expose]]
hostname = "app.example.com"
backend = "127.0.0.1:8080"
tls = "terminate"

[[expose]]
hostname = "git.example.com"
backend = "127.0.0.1:8443"
tls = "passthrough"
meta = { "k8s/auth" = "authentik" }
```

| Key | Required | Meaning |
| --- | --- | --- |
| `key_path` | yes | The connector's secret key. Created on first start if missing; relative paths resolve against the config file's directory. Keep it on persistent storage: a new key is a new connector that needs approving again |
| `server.id` | yes | The server's public key |
| `server.relays` | no | iroh relay URLs. The connector reaches the server through them and upgrades to a direct path when hole punching works |
| `server.addrs` | no | Direct UDP `host:port` addresses of the server; host names are resolved on every connect |
| `expose.hostname` | yes | Public hostname, case-insensitive, or a [wildcard](#wildcard-hostnames) such as `*.example.com`. Listed at most once |
| `expose.backend` | yes | `host:port` the connector dials, as seen from the connector |
| `expose.tls` | yes | `terminate`: TLS ends at the edge and the backend speaks plain HTTP/1.1. `passthrough`: the encrypted bytes reach the backend, which holds the certificate |
| `expose.meta` | no | String map passed to the [operator](operator.md) to select presets; at most 4 KiB per exposure |

Exposures reload without dropping the session on `SIGHUP` or when the file changes (a Kubernetes
ConfigMap update counts). Changing `key_path` or `[server]` needs a restart; the connector logs a
warning when it sees one.

### Wildcard hostnames

```toml
[[expose]]
hostname = "*.example.com"
backend = "127.0.0.1:8080"
tls = "terminate"
```

- `*` must be the whole first label and matches exactly one label: `a.example.com`, not
  `a.b.example.com` or `example.com`.
- An exact hostname always wins over the wildcard, whichever connector serves it, also while it is
  offline or uses the other `tls` mode.
- The grant must cover the wildcard itself, for example `--hosts '*.example.com'`.
- The backend receives the visitor's original `Host` header or SNI.
- DNS and the edge must send the wildcard to the server too; a `terminate` wildcard needs a
  wildcard certificate at the edge.

## Running it

### NixOS

With this flake as input `tunnelrs`:

```nix
imports = [ inputs.tunnelrs.nixosModules.default ];
services.tunnelrs.useBinaryCache = true;
services.tunnelrs.connector = {
  enable = true;
  server = {
    id = "<server-id>";
    relays = [ "https://relay.example.com:8443" ];
  };
  exposures = {
    "app.example.com".backend = "127.0.0.1:8080";
    "git.example.com" = {
      backend = "127.0.0.1:8443";
      tls = "passthrough";
    };
  };
};
```

| Option | Default | Meaning |
| --- | --- | --- |
| `server.id`, `server.relays`, `server.addrs` | | As in the config file |
| `exposures.<hostname>.backend` | | Backend `host:port` |
| `exposures.<hostname>.tls` | `"terminate"` | `terminate` or `passthrough` |
| `exposures.<hostname>.meta` | `{ }` | Operator metadata |
| `keyFile` | `null` | Existing key file (64 hex characters), passed as a systemd credential. When `null`, the key is generated in `/var/lib/tunnelrs-connector` |
| `useBinaryCache` | `false` | Trust `cache.luukblankenstijn.nl` so the package is downloaded instead of built |

The module writes `/etc/tunnelrs/connector.toml` and runs `tunnelrs-connector.service` as a
hardened dynamic user. Changing exposures and rebuilding reloads the service; changing the server or
key restarts it.

```console
$ journalctl -u tunnelrs-connector -g 'connector identity'
$ journalctl -u tunnelrs-connector -f
```

### Container

The image runs as UID 65532, so the key directory must be writable by that user. Mount the config
directory rather than the single file, so edits are picked up as reloads.

```console
$ mkdir -p tunnelrs/config tunnelrs/state
$ sudo chown 65532:65532 tunnelrs/state
$ $EDITOR tunnelrs/config/connector.toml
$ docker run -d --name tunnelrs-connector --restart unless-stopped --network host \
    -v ./tunnelrs/config:/etc/tunnelrs:ro \
    -v ./tunnelrs/state:/var/lib/tunnelrs \
    ghcr.io/luukblankenstijn/tunnelrs/connector:latest \
    --config /etc/tunnelrs/connector.toml
$ docker logs tunnelrs-connector 2>&1 | grep 'connector identity'
```

Set `key_path = "/var/lib/tunnelrs/key"` in that config. `--network host` makes `127.0.0.1` in
`backend` mean the host; without it, use an address the container can reach (a compose service
name, the host's LAN IP).

In Kubernetes, mount the config from a ConfigMap and the key from a Secret
(`key_path = "/etc/tunnelrs/key/key"`), and point `backend` at a Service such as
`app.default.svc.cluster.local:80`. Create the key once with `tunnelrs-ctl id --key connector.key`,
which also prints the connector ID, so the ID stays the same across pod restarts.

### Binary

Build with `nix build .#tunnelrs-connector` or `cargo build --release -p tunnelrs-connector`, then
run it as a service, for example with systemd:

```ini
[Unit]
Description=tunnelrs connector
Wants=network-online.target
After=network-online.target

[Service]
ExecStart=/usr/local/bin/tunnelrs-connector --config /etc/tunnelrs/connector.toml
ExecReload=/bin/kill -HUP $MAINPID
DynamicUser=yes
StateDirectory=tunnelrs-connector
Restart=always

[Install]
WantedBy=multi-user.target
```

with `key_path = "/var/lib/tunnelrs-connector/key"`. Logging follows `RUST_LOG` (default `info`).

## Approval

A new connector is `pending`: its session stays open and nothing is routed. Approve it with
[`tunnelrs-ctl`](ctl.md):

```console
$ tunnelrs-ctl list
$ tunnelrs-ctl approve <connector-id>
$ tunnelrs-ctl approve <connector-id> --hosts '*.lab.example.com' --hosts lab.example.com
```

Without `--hosts` the grant is exactly the hostnames the connector announced at that moment. With
`--hosts`, `*` matches exactly one DNS label. Approval applies to the live session; no restart
needed.

## Log messages

| Connector log | Meaning and fix |
| --- | --- |
| `connector identity … connector_id=<id>` | Printed on start; this ID is what you approve |
| `could not establish a session` / `reconnecting` | The server is unreachable: wrong `server.id`, the relay URL or direct address is wrong or blocked, or no relay and no address is configured |
| `session established` | Connected. Exposures follow as `announced exposures` |
| `route pending: an admin must approve this connector …` | Run `tunnelrs-ctl approve <id>` |
| `route denied … is not covered by the connector's grant` | The hostname was added after approval, or is outside `--hosts`. Approve again |
| `route denied … tls mode … is not granted` | The grant was limited with `--tls`. Approve again with that mode |
| `could not establish a session … server rejected this connector: connector is denied` (or `revoked`) | The server refuses this ID at the handshake, on every retry. Only `tunnelrs-ctl approve` lets it back in |
| `route in conflict … held by a pool with …` | Another connector serves this hostname with a different `tls` or `meta`, possibly while offline. Align them, or drop a stale route with `tunnelrs-ctl forget <hostname>` |
| `route accepted` | Live |

| Visitor sees | Meaning |
| --- | --- |
| `404` (or closed connection on `tls`) | The server has no such route, or the edge sends a `passthrough` hostname to the `http` listener (or the other way round) |
| `503` (or closed connection on `tls`) | The route exists but no connector serving it is online |
| `502` | The connector could not reach `backend` |
