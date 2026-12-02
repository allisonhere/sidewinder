# Arch packages

- `sidewinder/` builds the tagged release from GitHub.
- `sidewinder-git/` builds git main; its version comes from `git describe`.

Both install the binaries, user unit, desktop file and icons system-wide. The
Omarchy menu extension is not installed, since it edits the user's config.

## Releasing a new version

1. Set `pkgver` in `sidewinder/PKGBUILD` (reset `pkgrel=1`) once the tag exists.
2. Run `updpkgsums` in that directory to fill in the checksum.
3. Test with `makepkg -si`.
4. Regenerate `.SRCINFO`: `makepkg --printsrcinfo > .SRCINFO`.

## Publishing

Pushing to the AUR needs the maintainer's AUR account and SSH key:
clone `ssh://aur@aur.archlinux.org/sidewinder.git`, copy in `PKGBUILD` and
`.SRCINFO`, commit and push. Repeat for `sidewinder-git`.
