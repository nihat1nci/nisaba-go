"""Run the installed Rust dispatcher with the bundled isolated interpreter."""
import os
import sys

if not sys.flags.isolated or not sys.flags.no_site:
    raise SystemExit("Use the installed isolated Nisaba command.")
# Isolated mode excludes the working directory. Only add this trusted installation.
sys.path.insert(0, os.path.dirname(__file__))
import nisaba_native

raise SystemExit(nisaba_native.run(sys.argv[1:]))
