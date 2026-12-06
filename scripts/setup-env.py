from getpass import getpass
from pathlib import Path
import os

SUPPORTED_VARS = {
    "1": ("GITHUB_TOKEN", "GitHub personal access token (optional, raises API rate limits)"),
}


def main() -> None:
    print("Select optional credential to configure in local .env:")
    for choice, (var_name, desc) in SUPPORTED_VARS.items():
        print(f"  {choice}) {var_name} — {desc}")

    selection = input("Choice [1]: ").strip() or "1"
    if selection not in SUPPORTED_VARS:
        raise SystemExit("Invalid selection. Configuration was not changed.")

    var_name, _ = SUPPORTED_VARS[selection]
    secret = getpass(f"Enter {var_name} (input hidden): ").strip()
    if not secret:
        raise SystemExit("No credential entered. Configuration was not changed.")

    env_path = Path(".env")
    existing = env_path.read_text(encoding="utf-8").splitlines() if env_path.exists() else []
    lines = [line for line in existing if not line.startswith(f"{var_name}=")]
    lines.append(f"{var_name}={secret}")
    del secret

    flags = os.O_WRONLY | os.O_CREAT | os.O_TRUNC
    fd = os.open(env_path, flags, 0o600)
    with os.fdopen(fd, "w", encoding="utf-8") as handle:
        handle.write("\n".join(lines) + "\n")

    print(f"{var_name} saved to .env (never commit .env).")


if __name__ == "__main__":
    main()
