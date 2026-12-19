# tunnelrs-ctl

Admin CLI. It dials the server over iroh with its own key, which must be listed in the server's
`admin_keys` with role `admin` (`watcher` keys can only run `watch`).

## Setup

```console
$ tunnelrs-ctl id
09fa6a5996a213923b32f2fca58cf565de0f91cbaf3dad86542be8f56c8ca62e
```

This creates `~/.config/tunnelrs/ctl.key` on first use. Add the printed ID to the server's
`admin_keys` as `admin` (NixOS: `services.tunnelrs.server.adminKeys."<id>" = "admin";`), then write
`~/.config/tunnelrs/ctl.toml`:

```toml
[server]
id = "<server-id>"
relays = ["https://relay.example.com:8443"]
addrs = ["tunnel.example.com:7842"]
```

| Key | Meaning |
| --- | --- |
| `key_path` | Optional. Defaults to `ctl.key` next to the default config; `~/` is expanded |
| `server` | Same fields as the connector's [`[server]`](connector.md#configuration-file) |

The config path is `--config`, else `$TUNNELRS_CTL_CONFIG`, else
`$XDG_CONFIG_HOME/tunnelrs/ctl.toml`. The server container image sets `TUNNELRS_CTL_CONFIG`, so
inside the pod `kubectl exec … -- tunnelrs-ctl list` works without flags.

### Home Manager

With this flake as input `tunnelrs`, the module installs `tunnelrs-ctl` and writes `ctl.toml`:

```nix
imports = [ inputs.tunnelrs.homeManagerModules.default ];
programs.tunnelrs-ctl = {
  enable = true;
  server = {
    id = "<server-id>";
    relays = [ "https://relay.example.com:8443" ];
  };
};
```

| Option | Default | Meaning |
| --- | --- | --- |
| `server.id`, `server.relays`, `server.addrs` | | As in `ctl.toml` |
| `keyFile` | `null` | Existing key file, e.g. from agenix or sops-nix. When `null`, `ctl.key` is generated on first use |

Then run `tunnelrs-ctl id` and add the ID to the server's `admin_keys`.

`error: server closed the connection: unknown admin key` means the server does not know this ID.
The server reads `admin_keys` only at startup, so restart it after adding a key.

## Commands

| Command | Does |
| --- | --- |
| `id [--key FILE]` | Print this key's ID. With `--key`, print the ID of that key file instead, generating it if missing; works for server, connector and operator keys too |
| `list` | Connectors with enrollment, live sessions, granted patterns, granted TLS modes and requested hostnames |
| `approve <id> [--hosts PATTERN]… [--tls MODE]…` | Approve a connector, see below |
| `deny <id>` | Deny a connector and close its sessions |
| `revoke <id>` | Remove an approved connector's grant and close its sessions |
| `routes` | Routes with TLS mode, live/offline state, pool size and members, plus every rejected claim with its reason |
| `forget <hostname>` | Drop a stored offline route so another connector can take the hostname |
| `watch` | Stream route changes until ctrl-c |

### approve

- Works on any connector the server has seen, so the connector must have connected once.
- Without `--hosts` the grant is exactly the hostnames the connector currently announces.
  Run it again after adding exposures.
- `--hosts` may repeat; `*` matches exactly one DNS label (`*.lab.example.com` covers
  `a.lab.example.com`, not `a.b.lab.example.com` or `lab.example.com`).
- `--tls terminate` / `--tls passthrough` limits the allowed modes; without it any mode is allowed.
- Approving again replaces the grant, so pass every pattern you want to keep.
- It also re-admits a denied or revoked connector, the only way to do so.

### Route states

| State | Meaning |
| --- | --- |
| `live` | At least one connector serving it is connected |
| `offline` | All its connectors are gone; the hostname stays reserved for `offline_expiry_secs` (24h), then the route is withdrawn |
| `pending` / `denied` / `conflict` | Claim not routed; `routes` shows the reason |
