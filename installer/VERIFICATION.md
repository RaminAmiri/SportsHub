# Windows verification

The workflow runs on main pushes and manual runs from main. It checks Microsoft Defender before compiling and fails closed if the scanner, recent definitions or detection history are unavailable. It uses a fresh Windows 2022 runner, a pinned Rust MSVC toolchain, the Cargo lockfile and the Windows SDK. No local profile, credentials or compiled SportsHub files are inputs.

The Windows playback DLL comes from the [VesperTV 1.0.77 Windows release](https://github.com/NoXqc/VesperTV/releases/tag/1.0.77). Both archive and extracted file are pinned in installer/prepare.ps1. The archive digest matches GitHub release metadata. These checks establish file identity only.

## Review and release

The previous local build triggered a Bearfoos.A!ml detection. Keep the review variable unset while this is unresolved. A successful CI scan alone does not resolve that alert. On any detection, stop and review the affected files and toolchain. Do not add Defender exclusions.

The first run records the executable hash in the Actions summary and runs tests without uploading binaries. To release after independent security review and resolution of the alert, a repository administrator records the reviewed full main commit SHA in the Actions repository variable REVIEWED_SPORTSHUB_COMMIT. Run SportsHub Windows verification manually on main for that same commit. All checks repeat before packaging. A new commit requires new review.

The MSI is scanned, extracted without installation and checked against the staged files. A successful manual run makes the MSI and SHA256SUMS.txt available as a private Actions artifact for seven days. The workflow has read-only repository permissions and does not publish a public release or sign the installer. Compare the installer SHA-256 with the run summary before installation.
