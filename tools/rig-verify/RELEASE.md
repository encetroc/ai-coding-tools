# Linux release and trust

Build on the recorded Linux x86-64 (CachyOS) toolchain with the checked-in lockfile. Run the README checks, retain dist/*.build and compare SHA-256 after rebuilding with `CARGO_TARGET_DIR=target/reproduce scripts/release`. Pin the OS, compiler, linker and dependency inputs when reproducing. The script normalizes source paths and builds offline. The build identifier is the version plus checksum. Never publish a modified artifact under an existing public version.

Only an authorized release operator should sign the resulting single-file checksum manifest using a dedicated publisher key. The command template is

```sh
ssh-keygen -Y sign -f "$RELEASE_KEY" -n rig-verify dist/rig-verify-1.0.0-linux-x86_64.sha256
```

The version and platform are part of the signed filename inside the manifest. Distribute the binary, .sha256 and .sha256.sig together. This checkout includes no production key, public URL or signature.

Obtain the allowed publisher's SSH public key independently of the download. Verify its fingerprint with the publisher through a trusted channel. In a user-owned protected location create an OpenSSH allowed_signers file containing exactly `rig-verify-release ssh-ed25519 TRUSTED_PUBLIC_KEY_BASE64`, replacing the placeholder. Protect the file and installer from modification. Never trust a key supplied alongside an untrusted artifact. Use scripts/install only from a reviewed source checkout. A consumer needs Bash, coreutils, OpenSSH ssh-keygen and curl for HTTPS.

```sh
scripts/install signed 1.0.0 "$TRUSTED_HTTPS_RELEASE_DIRECTORY" "$HOME/.config/rig-verify/allowed_signers"
"$HOME/.local/bin/rig-verify" --version
"$HOME/.local/bin/rig-verify" doctor --json
```

The installer stages files in the destination filesystem, checks the signature with a fixed identity and namespace, compares the full expected manifest with the computed digest and filename, then checks the binary version. Invalid signatures, hashes, versions and incompatible majors abort. Signed mode also accepts a directory for offline transfer. Local mode explicitly assumes a trusted local build, checks its checksum and refuses URLs.

For upgrades repeat with the chosen newer version. Activation uses atomic symlink replacement and preserves the previous managed target. Use `scripts/install rollback` to reactivate that local target. Protect ~/.local/bin from other writers. The installer does not enforce version freshness. Select an approved version explicitly and retire revoked keys.
