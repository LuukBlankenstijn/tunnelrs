{ lib }:

let
  inherit (lib) mkOption types;
in
{
  id = mkOption {
    type = types.str;
    description = "Endpoint ID (public key) of the tunnelrs server.";
  };
  relays = mkOption {
    type = types.listOf types.str;
    default = [ ];
    example = [ "https://relay.example.com" ];
    description = "iroh relay URLs used to reach the server when direct UDP is not possible.";
  };
  addrs = mkOption {
    type = types.listOf types.str;
    default = [ ];
    example = [ "203.0.113.5:7842" ];
    description = "Direct UDP socket addresses of the server.";
  };
}
