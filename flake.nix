{
  description = "Native libraries for the Realpolitik window";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { nixpkgs, ... }:
    let
      pkgs = nixpkgs.legacyPackages.x86_64-linux;
      windowLibraries = with pkgs; [
        libGL
        libxkbcommon
        wayland
        libx11
        libxcursor
        libxi
        libxrandr
      ];
    in
    {
      devShells.x86_64-linux = {
        default = pkgs.mkShell {
          LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath windowLibraries;
        };
        window-check = pkgs.mkShell {
          LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath windowLibraries;
          packages = with pkgs; [
            sway
            grim
          ];
        };
      };
    };
}
