"""Create new, private database credentials once. Run on the deployment host."""
import argparse
import os
from pathlib import Path
import secrets

Root = Path(__file__).resolve().parent


def Prepare(Folder, Disposable=False):
    # Refuse to replace existing credentials on an initialized instance.
    Folder.mkdir(mode=0o755 if Disposable and os.name == "nt" else 0o700, parents=True, exist_ok=False)
    Pg = secrets.token_hex(32)
    Redis = secrets.token_hex(32)
    Values = {
        "PostgresAdmin": secrets.token_hex(32),
        "PostgresApp": Pg,
        "PostgresUrl": f"postgresql://gateway:{Pg}@db:5432/bedboard",
        "RedisUrl": f"redis://:{Redis}@cache:6379/0",
        "RedisConfig": f"requirepass {Redis}\nappendonly yes\nappendfsync everysec\nmaxmemory-policy noeviction",
    }
    for Name, Data in Values.items():
        Pathname = Folder / Name
        Pathname.write_text(Data + "\n", encoding="ascii", newline="\n")
        # The enclosing directory is private. Each service receives only its own
        # file mounts, readable by its unprivileged container user.
        Pathname.chmod(0o444)
    print("[Bedboard:Setup] Created storage credentials. Statistics remain disabled.")


if __name__ == "__main__":
    Parser = argparse.ArgumentParser(description=__doc__)
    Parser.add_argument("--directory", type=Path, default=Root / ".runtime")
    Prepare(Parser.parse_args().directory)
