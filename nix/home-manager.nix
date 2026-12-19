{
  config,
  lib,
  pkgs,
  ...
}:

let
  inherit (lib) mkEnableOption mkIf mkOption types;
  cfg = config.programs.tunnelrs-ctl;
in
{
  options.programs.tunnelrs-ctl = {
    enable = mkEnableOption "tunnelrs-ctl, the tunnelrs admin CLI";
    package = mkOption {
      type = types.package;
      description = "The tunnelrs-ctl package to use.";
    };
    keyFile = mkOption {
      type = types.nullOr types.str;
      default = null;
      example = "/run/agenix/tunnelrs-ctl-key";
      description = ''
        File holding the ctl secret key (64 hex characters); `~/` is expanded. When null,
        tunnelrs-ctl generates ~/.config/tunnelrs/ctl.key on first use. `tunnelrs-ctl id` prints
        the key's ID for the server's adminKeys.
      '';
    };
    server = import ./server-addr.nix { inherit lib; };
  };

  config = mkIf cfg.enable {
    home.packages = [ cfg.package ];
    xdg.configFile."tunnelrs/ctl.toml".source = (pkgs.formats.toml { }).generate "tunnelrs-ctl.toml" (
      { inherit (cfg) server; } // lib.optionalAttrs (cfg.keyFile != null) { key_path = cfg.keyFile; }
    );
  };
}
