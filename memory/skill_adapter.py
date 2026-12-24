"""Profile-free dependencies for the pinned Hermes editor. Only Rust provides input."""
from collections import Counter
from contextlib import suppress
import logging
from pathlib import Path
import re
from typing import Any, Optional

from agent.skill_utils import (
    parse_frontmatter as _parse_frontmatter, extract_skill_description,
    is_skill_description_truncated_for_prompt, SKILL_PROMPT_DESC_LIMIT,
)
from hermes_constants import get_hermes_home
import hermes_yaml as yaml
from tools.skill_manager_guards import _refusal as _err, _is_path_redirect
from tools.skills_guard import scan_skill, should_allow_install, format_scan_report
from utils import atomic_write_text

logger = logging.getLogger(__name__)


def get_skill_desc_limit():
    return SKILL_PROMPT_DESC_LIMIT


def _skills_dir():
    return get_hermes_home() / "skills"


def _resolve_skill_dir(name, category=None):
    if category or not re.fullmatch("[a-z0-9][a-z0-9-]{0,63}", name):
        raise ValueError()
    return _skills_dir() / name


def _find_skill(name):
    directory = _resolve_skill_dir(name)
    if (directory / "SKILL.md").is_file():
        return {"path": directory}
    return None


def _locate_for_write(name, action):
    entry = _find_skill(name)
    if not entry or action != "edit":
        return None, _err("Missing skill")
    return entry["path"], None


def _background_review_read_before_write_guard(name, target, action, label):
    if (action != "edit" or label != "SKILL.md" or target != _resolve_skill_dir(name) / label
            or _is_path_redirect(target) or _is_path_redirect(target.parent)):
        return _err("Unsupported target")
    return None


def _scan_required():
    return True


def _scan_baseline(skill_dir, target):
    # Always scan every file. No grandfathered findings.
    return None, None, None
