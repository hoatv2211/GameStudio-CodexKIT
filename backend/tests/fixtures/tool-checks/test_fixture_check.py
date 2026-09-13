import os
from pathlib import Path
import subprocess
import sys
import time
import unittest


class FixtureCheck(unittest.TestCase):
    def test_backend_owned_profile(self):
        root = Path.cwd()
        self.assertNotIn("TOOL_BROKER_TEST_SECRET", os.environ)
        if (root / ".tool-check-close-pipes").exists():
            (root / ".tool-check-ready").write_text("ready", encoding="utf-8")
            os.close(1)
            os.close(2)
            time.sleep(5)
            os._exit(0)
        if (root / ".tool-check-cancel").exists():
            (root / ".tool-check-ready").write_text("ready", encoding="utf-8")
            child = "from pathlib import Path; import sys, time; time.sleep(.3); Path(sys.argv[1]).write_text('survived', encoding='utf-8')"
            subprocess.Popen([sys.executable, "-c", child, str(root / ".tool-check-cancel-descendant-survived")])
            time.sleep(5)
        if (root / ".tool-check-timeout").exists():
            (root / ".tool-check-ready").write_text("ready", encoding="utf-8")
            child = "from pathlib import Path; import sys, time; time.sleep(.3); Path(sys.argv[1]).write_text('survived', encoding='utf-8')"
            subprocess.Popen([sys.executable, "-c", child, str(root / ".tool-check-timeout-descendant-survived")])
            time.sleep(5)
        if (root / ".tool-check-parent-exits").exists():
            marker = root / ".tool-check-descendant-survived"
            child = (
                "from pathlib import Path; import sys, time; "
                "Path(sys.argv[1]).write_text('started', encoding='utf-8'); "
                "time.sleep(2); Path(sys.argv[2]).write_text('survived', encoding='utf-8')"
            )
            subprocess.Popen([sys.executable, "-c", child, str(root / ".tool-check-descendant-started"), str(marker)])
            return
        if (root / ".tool-check-parent-exits-output").exists():
            child = (
                "from pathlib import Path; import sys, time; "
                "print('x' * (1024 * 1024 + 1)); sys.stdout.flush(); "
                "time.sleep(2); Path(sys.argv[1]).write_text('survived', encoding='utf-8')"
            )
            subprocess.Popen([sys.executable, "-c", child, str(root / ".tool-check-output-descendant-survived")])
            time.sleep(0.1)
            return
        if (root / ".tool-check-output-limit").exists():
            print("x" * (1024 * 1024 + 1))
        if (root / ".tool-check-redacted-output-limit").exists():
            print("-----BEGIN " + "PRIVATE KEY-----")
            print("x" * (1024 * 1024 + 1))
        print("fixture-safe API_KEY=fixture-private")


if __name__ == "__main__":
    unittest.main()
