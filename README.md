# tunnelrs

Expose HTTP and TLS services from private networks without opening inbound ports.
A **connector** next to your app dials out to a **server** over [iroh](https://iroh.computer) (QUIC),
announces the hostnames it serves, and the server forwards visitor traffic back over that session.
Every party is identified by a key; new connectors wait until an admin approves them.

```
visitor ──> edge (ingress / reverse proxy) ──> server  <══ iroh ══  connector ──> backend
                     ^                           │                   (dials out)
                     └── routing objects ── operator (watches routes)
```

## Components

| Binary | What it does | Docs |
| --- | --- | --- |
| `tunnelrs-server` | Hub. Accepts connector sessions, stores grants and routes (SQLite), serves visitor traffic on a plain HTTP listener (`terminate`) and a TLS SNI listener (`passthrough`) | [docs/server.md](docs/server.md) |
| `tunnelrs-connector` | Runs next to the backend. Dials the server, announces its exposures, forwards streams to the backend | [docs/connector.md](docs/connector.md) |
| `tunnelrs-ctl` | Admin CLI: list, approve, deny, revoke, routes, watch | [docs/ctl.md](docs/ctl.md) |
| `tunnelrs-operator` | Optional. Turns the server's routes into Ingress / Traefik / Gateway API objects in Kubernetes | [docs/operator.md](docs/operator.md) |

The server is never the edge: something in front of it (Traefik, Caddy, nginx, an ingress
controller) terminates or passes through TLS and sends the traffic to the server's listeners.
[design.md](design.md) has the full design.

## Connect a client

You need two values from whoever runs the server: the **server ID** and its **relay URL** (or a
direct `host:port`). See [docs/server.md](docs/server.md#find-the-server-id) to look them up.

**1. Configure the connector.** On NixOS, with this flake as input `tunnelrs`:

```nix
imports = [ inputs.tunnelrs.nixosModules.default ];
services.tunnelrs.useBinaryCache = true;
services.tunnelrs.connector = {
  enable = true;
  server = {
    id = "<server-id>";
    relays = [ "https://relay.example.com:8443" ];
  };
  exposures."app.example.com".backend = "127.0.0.1:8080";
};
```

Containers, plain binaries and the full config reference are in
[docs/connector.md](docs/connector.md).

**2. Start it and note the connector ID.** It is logged on every start:

```console
$ journalctl -u tunnelrs-connector -g 'connector identity'
… connector identity; an admin approves it with `tunnelrs-ctl approve 4289…d914` connector_id=4289…d914
```

**3. Approve it on the server.** The connector shows up as `pending` with the hostnames it asked for:

```console
$ tunnelrs-ctl list
$ tunnelrs-ctl approve <connector-id>
```

`approve` without `--hosts` grants exactly the hostnames the connector requested right now.

**4. Check the route.**

```console
$ tunnelrs-ctl routes
```

The connector logs `route accepted` per hostname. Point the hostname's DNS at your edge; with the
operator the routing object appears by itself, without it route the hostname to the server's
`http` listener (or `tls` for `passthrough`).

**Adding a hostname later:** add the exposure, then run `tunnelrs-ctl approve <connector-id>` again.
Until then the new hostname logs `route denied … is not covered by the connector's grant`.
Approving replaces the grant, see [docs/ctl.md](docs/ctl.md#approve).

## Install

| Source | Use |
| --- | --- |
| Nix flake | `packages.<system>.tunnelrs-{server,connector,ctl,operator}`, `nixosModules.default` (server, connector), `homeManagerModules.default` (`tunnelrs-ctl` with its config), `overlays.default`. Binary cache: `cache.luukblankenstijn.nl` |
| Containers | `ghcr.io/luukblankenstijn/tunnelrs/{server,connector,operator}`, tags `main`, `sha-<commit>`, release tags (`v0.1.1`) and `latest`. The server image also contains `tunnelrs-ctl` |
| Cargo | `cargo build --release`; binaries land in `target/release` |

The NixOS module options are listed in [docs/server.md](docs/server.md#nixos) and
[docs/connector.md](docs/connector.md#nixos). Kubernetes manifests for the server and operator are
in [deploy/kubernetes](deploy/kubernetes).

## Development

```console
$ nix develop             # toolchain + sqlx-cli, DATABASE_URL points at .sqlx-dev.db
$ cargo test --workspace
$ nix flake check         # tests, clippy and the NixOS VM test
```

SQL queries are checked at compile time; after changing one, run `cargo sqlx prepare --workspace`
and commit `.sqlx/`.
