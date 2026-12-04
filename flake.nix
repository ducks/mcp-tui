{
  description = "mcp-tui: browsable terminal applications over MCP";
  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
  outputs = { self, nixpkgs }: let
    systems = [ "x86_64-linux" "aarch64-linux" "aarch64-darwin" ];
    each = nixpkgs.lib.genAttrs systems;
  in {
    packages = each (system: let pkgs = import nixpkgs { inherit system; }; in {
      default = pkgs.rustPlatform.buildRustPackage {
        pname = "mcp-tui";
        version = "20261130.0.0";
        src = pkgs.lib.cleanSource ./.;
        cargoLock.lockFile = ./Cargo.lock;
        nativeBuildInputs = [ pkgs.pkg-config ];
        buildInputs = pkgs.lib.optionals pkgs.stdenv.hostPlatform.isLinux [ pkgs.dbus ];
        nativeCheckInputs = [ pkgs.python3 ];
        # The network sandbox disallows loopback sockets; run transport tests in make check.
        checkFlags = [ "--skip=unrelated_server_over_streamable_http" "--skip=reconnect_after_server_restart_refreshes_catalog_without_tool_retries" ];
      };
    });
    devShells = each (system: let pkgs = import nixpkgs { inherit system; }; in {
      default = pkgs.mkShell {
        packages = with pkgs; [ rustc cargo rustfmt clippy pkg-config python3 gnumake ];
      };
    });
  };
}
