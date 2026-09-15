{
  description = "A journal that opens today's file in one word";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = {
    self,
    nixpkgs,
  }: let
    systems = ["x86_64-linux" "aarch64-linux" "x86_64-darwin" "aarch64-darwin"];
    forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
  in {
    packages = forAllSystems (pkgs: rec {
      midjournal = pkgs.callPackage ./nix/package.nix {};
      midjournal-nvim = pkgs.callPackage ./nix/plugin.nix {};
      default = midjournal;
    });

    devShells = forAllSystems (pkgs: {
      default = pkgs.mkShell {
        packages = with pkgs; [cargo rustc clippy rustfmt rust-analyzer just];
      };
    });

    formatter = forAllSystems (pkgs: pkgs.alejandra);

    nixosModules.midjournal = import ./nix/module.nix self;
    nixosModules.default = self.nixosModules.midjournal;
  };
}
