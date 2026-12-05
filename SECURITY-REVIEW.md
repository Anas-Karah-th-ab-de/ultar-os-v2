# Security review

**Review date:** 2026-12-03  
**Reviewed revision:** `a3219a5f1d14947c456b5d15fadd067e55a5f1b6` (`main`)  
**Scope:** Read-only review of the public repository's security documentation and selected configuration. This is not a full source audit, penetration test, build/CI run, or hardware validation.

## Summary

Ultar OS has a thoughtful security architecture and documents meaningful controls: per-app identities and cells, a default-deny firewall design, signed updates, and A/B update testing. The project is **not yet ready for production use with sensitive data**: the security roadmap still lists privileged services, boot-chain integrity, and per-device DMA isolation as unfinished. Much of the assurance described is based on documentation and QEMU rather than validation on target hardware.

## Findings

| # | Severity | Area | Evidence | Risk and recommended action |
|---|---|---|---|---|
| 1 | HIGH | Privileged services / least privilege | `docs/ROADMAP-SECURITY.md` §S1 says root services remain, including network and UI services; `docs/SECURITY-THREAT-MODEL.md` lists these as an exception. | A compromised privileged service can bypass app and service isolation. Split network- and UI-facing work into narrowly scoped services; add a release CI assertion that only explicitly justified processes run as UID 0. |
| 2 | HIGH | Verified boot and rollback protection | `docs/integration/boot-ab.md` ("Behaviour and limits › Limits") lists K5 verity verification, rollback index, and a post-firmware hardware watchdog as not done; `docs/ROADMAP-SECURITY.md` §§S6–S8 lists key separation, integrity/rollback protection, and Secure Boot as pending. | A/B fallback and package signatures do not by themselves prove the booted system is unmodified or prevent an older vulnerable release from booting. Complete and test the verified chain, anti-rollback mechanism, and signing-key separation before release. |
| 3 | HIGH | DMA isolation | `docs/integration/iommu.md` ("Verhalten und Grenzen", table of stages V1–V4) describes V1 as one shared mapping of usable RAM for all devices; per-device DMA-buffer domains (V2) and real-hardware validation (V4) remain open. | A device with DMA access is not yet isolated to its own buffers. Implement per-device domains and fault reporting, then validate the protection on target hardware with negative tests. |
| 4 | MEDIUM | Network exposure / device mesh | `rootfs/etc/ultar/firewall` opens TCP and UDP port `47810`; its comments describe pairing with a six-digit code. | This is an intentional network exception, but its activation conditions and pairing protections should be verified. Keep it closed unless mesh is enabled; test rate limiting, replay resistance, and authenticated session setup, and document the expected exposure. |

## Release priorities

1. Finish least-privilege service separation and enforce it in CI against the actual release image.
2. Close the verified-boot, rollback, and signing-key gaps with negative tests (modified and downgraded images must not boot).
3. Restrict DMA per device and verify behavior on actual hardware.
4. Confirm mesh listener lifecycle and pairing protections; add a CI test for the firewall configuration.

## Limitations

The findings above are based on the referenced repository materials at the reviewed revision. No vulnerability reproduction, source-wide audit, independent build, or physical-device test was performed. Re-check the implementation and documentation together before treating any item as resolved.