# Server

`tunnelrs-server` accepts connector sessions over iroh, keeps enrollment, grants and routes in
SQLite, and forwards visitor traffic from two TCP listeners to the connectors. It never holds
port 443 and never touches certificates: an edge in front of it does.

| Listener | Receives | Routes by |
| --- | --- | --- |
| `http_listen` | Plain HTTP (HTTP/1.1 or h2c) for `terminate` routes, after the edge ended TLS | `Host` header, per request; WebSocket upgrades work |
| `tls_listen` | Raw TLS for `passthrough` routes | SNI of the ClientHello |
| `iroh.bind` (UDP) | Connector sessions, `tunnelrs-ctl` and the operator | Key and ALPN |

`X-Forwarded-*` headers from the edge are passed on unchanged; the server adds none.

## Configuration file

```toml
key_path = "/var/lib/tunnelrs-server/key"
database = "/var/lib/tunnelrs-server/state.db"
http_listen = "127.0.0.1:8080"
tls_listen = "127.0.0.1:8443"
offline_expiry_secs = 86400

[iroh]
bind = "0.0.0.0:7842"
relays = ["https://relay.example.com:8443"]

[[admin_keys]]
id = "7009ade18de0f5c077a42b210dd99bf55ab17a8b440c67a057b6b196ec148866"
role = "admin"

[[admin_keys]]
id = "311647e83ce93f3747adb8e7867fcbe9b9cf55ecd9f117b4c093bf47f44a3f5b"
role = "watcher"
```

| Key | Required | Meaning |
| --- | --- | --- |
| `key_path` | yes | Server secret key, created if missing. Its public half is the **server ID** every client dials |
| `database` | yes | SQLite file with enrollment, grants and the last announcement per connector |
| `http_listen`, `tls_listen` | yes | `ip:port` of the two listeners |
| `offline_expiry_secs` | no, 86400 | How long a route whose connectors are all offline keeps its hostname before it is withdrawn |
| `iroh.bind` | no | UDP `ip:port` for direct connections. Without it a random port is used and clients depend on a relay |
| `iroh.relays` | no | iroh relay URLs the server stays reachable through. Clients must list the same relay |
| `admin_keys` | no | Keys allowed to administer: `admin` runs every `tunnelrs-ctl` command, `watcher` only receives the route stream (the operator). Get a key's ID with `tunnelrs-ctl id` |

## Connectivity

The server needs either a reachable UDP port or a relay; supporting both is best.

| Setup | Server exposure | Notes |
| --- | --- | --- |
| Inbound UDP on `iroh.bind` | One UDP port | Clients list it in `server.addrs`; always direct |
| Own relay (`iroh-relay`) | None | The relay needs a public IP and DNS name. Clients connect via the relay and upgrade to direct when hole punching works |

## Find the server ID

The server logs its ID on every start and prints it on stdout. With access to the key file,
`tunnelrs-ctl id --key <key file>` prints it too.

```console
$ journalctl -u tunnelrs-server -g 'endpoint ready'
$ kubectl -n tunnelrs logs statefulset/tunnelrs-server | grep 'endpoint ready'
… iroh endpoint ready endpoint_id=5387b0ee57707157ac4b3107c339e88659913bc2cb32b90dd6f0a0bf9d764d62
```

Hand clients this ID together with the relay URL or the public `host:port` of `iroh.bind`.

## Edge

Send each public hostname to the matching listener:

| Route mode | Edge does | Forward to |
| --- | --- | --- |
| `terminate` | Ends TLS with its own certificate | `http_listen` |
| `passthrough` | Routes by SNI without decrypting | `tls_listen` |

In Kubernetes the [operator](operator.md) creates these routing objects. Elsewhere configure the
edge by hand, for example in Caddy:

```
app.example.com {
	reverse_proxy 127.0.0.1:8080
}
```

## NixOS

```nix
imports = [ inputs.tunnelrs.nixosModules.default ];
services.tunnelrs.server = {
  enable = true;
  iroh.relays = [ "https://relay.example.com:8443" ];
  openFirewall = true;
  adminKeys."<tunnelrs-ctl id>" = "admin";
};
```

| Option | Default | Meaning |
| --- | --- | --- |
| `httpListen` | `"127.0.0.1:8080"` | `http_listen` |
| `tlsListen` | `"127.0.0.1:8443"` | `tls_listen` |
| `iroh.bind` | `"0.0.0.0:7842"` | `iroh.bind`; `null` for a random port |
| `iroh.relays` | `[ ]` | `iroh.relays` |
| `adminKeys` | `{ }` | Attribute set of ID to `"admin"` or `"watcher"` |
| `offlineExpirySecs` | `86400` | `offline_expiry_secs` |
| `keyFile` | `null` | Existing key file, passed as a systemd credential. When `null` the key is generated in `/var/lib/tunnelrs-server` |
| `openFirewall` | `false` | Open the `iroh.bind` UDP port. The HTTP and TLS listeners are never opened |

Enabling the server also installs `tunnelrs-ctl`.

## Kubernetes

[`deploy/kubernetes/server.yaml`](../deploy/kubernetes/server.yaml) runs the server as a
StatefulSet with a 1 GiB volume for the database, a `tunnelrs` Service (8080/tcp, 8443/tcp,
7842/udp) for the edge and the operator, and a `tunnelrs-iroh` LoadBalancer for direct UDP.
Before applying it:

1. Generate the server and ctl keys and print their IDs; `tunnelrs-ctl id --key` writes a new key
   when the file does not exist yet:
   `tunnelrs-ctl id --key server.key` and `tunnelrs-ctl id --key ctl.key`.
2. Create the Secret with the server key as `key` and the ctl key as `ctl`:
   `kubectl -n tunnelrs create secret generic tunnelrs-server-key --from-file=key=server.key --from-file=ctl=ctl.key`.
3. Replace `SERVER_ID` (twice), `CTL_ID` and `OPERATOR_ID` (see [operator.md](operator.md#kubernetes))
   in the ConfigMap.
4. Add `relays` under `[iroh]` if clients come in through a relay.

The image includes `tunnelrs-ctl`, configured through `ctl.toml` in the same ConfigMap:

```console
$ kubectl -n tunnelrs exec statefulset/tunnelrs-server -- tunnelrs-ctl list
```
