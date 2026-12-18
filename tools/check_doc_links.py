#!/usr/bin/env python3
from fnmatch import fnmatchcase
import os
import re
import sys
import urllib.parse

# 1. Regex to find standard markdown links: [text](link)
# 标签内允许一层方括号片段；各分支起始字符互斥，避免重复文本触发回溯。
LINK_REGEX = re.compile(
    r'''!?\[((?:[^\[\]\n]|\[[^\]\n]*\])*)\]'''
    r'''\(\s*(<[^<>\n]+>|[^\s)]+)(?:[ \t]+(?:"[^"\n]*"|'[^'\n]*'))?\s*\)'''
)
EXTERNAL_URL_PATTERN = re.compile(
    r"""(?<![\w/])(?:[a-zA-Z][a-zA-Z0-9+.-]*://|mailto:|//)[^\s<>()\[\]\x60"'，。；、]+"""
)
LINK_SCHEME_PATTERN = re.compile(r'^([a-zA-Z][a-zA-Z0-9+.-]*):')

# 2. Regex to find inline paths starting with known repo directories
# e.g., apps/Linux_qt, core/writer_core/src/sync/mod.rs, bindings/android
PATH_PATTERN = re.compile(
    r'(?<![\w./\\-])(?:\.\.?/)*'
    r'(?:apps|core|bindings|docs|tools|scripts|packaging|third_party|\.github)/'
    r'[a-zA-Z0-9_\-./]+(?:\*\.[a-zA-Z0-9_-]+)?'
)

# 3. Regex to find filenames with specific extensions
# e.g., desktop_ime_notes.md, git_backend.rs, Cargo.toml
FILE_PATTERN = re.compile(
    r'\b[a-zA-Z0-9_\-\.]+\.(?:md|rs|json|toml|kt|qml|yml|kts|udl|sh)\b'
)

WHITELIST_FILENAMES = {
    'index.json', 'workspace.json', 'starmap.json', 'writing_stats.json',
    'note.md', 'outline.md', 'scene.md', 'character_notes.md', 'timeline_notes.md', 'draft.md',
    'settings.sync.json', 'settings.local.json', 'sync_secrets.local.json', 'state.local.json',
    'conflicts.json', 'manifest.sync.json', 'sync_config.json',
    'config.local.json', 'recent_edits.json', 'sync_state.json',
    'chapter.remote-conflict-YYYYMMDD-HHMMSS.md',
    'SyncController.qml', 'schema.rs', 'chapter_store.rs', 'analyzer.rs',
    'writer_core.kt',

    'settings.json', 'graph.json', 'migration.json',
    'harmony_build.yml',

    # 不随仓库分发的配置文件：SDK 自带 schema / 本机 CLI 生成物。
    # 引用它们的文档是准确的，不能按"仓库里找不到"判为断链。
    'shareFiles.json',  # SDK: <sdk>/default/openharmony/toolchains/modulecheck/
    'opencode.json',    # devecocli init --mcp 生成的 .opencode 本机配置，不入库
    'SKILL.md',         # devecocli init --skill 写入 .opencode/skills/**，不入库
    'loader.json',      # Hvigor 构建产物（<module>/build/<product>/intermediates/loader/<target>/），不入库
}

WHITELIST_PATHS = {
    'apps/android/NativeCoreBridge',
    'bindings/android',
    # DevEco skill 安装的脚本（.opencode/skills/hmos-connect-api-cli-skill/scripts/...），
    # 不随仓库分发；publish 脚本在运行时从该路径查找，引用它的文档是准确的。
    'scripts/connect-api-cli.js',
}

# These are data or downloads documented by name, not checked-in source files.
# This applies only to prose; an explicit Markdown link still needs a target.
MODEL_ASSET_FILENAMES = {
    'config.json', 'tokenizer.json', 'tokenizer_config.json', 'special_tokens_map.json',
}
NON_REPO_FILENAMES_BY_DOC = {
    'crates/sujian-proof/tools/calibration/README.md': {'stats.json'},
    'packaging/correction/README.md': MODEL_ASSET_FILENAMES,
    'packaging/correction/THIRD_PARTY_MODEL_NOTICES.md': MODEL_ASSET_FILENAMES,
    # Runtime formats and paths that are generated in the user's data directory.
    'core/writer_core/src/storage/README.md': {
        'app_groups.sync.json', 'references.json', 'current_device.json', 'meta.json',
        'gc_maintenance.local.json',
    },
    'core/writer_core/src/sync/README.md': {
        'app_groups.sync.json', 'targets.sync.json', 'sync_runtime.json',
        'root.json', 'references.json', 'agreements.local.json',
        'gc_maintenance.local.json',
    },
    'core/writer_core/src/settings/README.md': {'current_device.json'},
    'core/writer_core/src/starmap/README.md': {'references.json', 'meta.json'},
    'core/writer_core/src/correction/README.md': {'correction.local.json'},
    'core/writer_core/src/writing_stats/README.md': {'checkpoints.index.json'},
    'apps/Linux_qt/src/agent_cli/README.md': {'agent-cli.json'},
    'apps/Linux_qt/src/platform/README.md': {'linux_qt_desktop.json', 'windows_qt_desktop.json'},
}

# Legacy files that are only allowed in specific contexts (AGENTS.md or lines with
# legacy/deleted keywords). In all other contexts they are treated as broken references.
LEGACY_CONTEXT_FILENAMES = {
    'document_handler.rs', 'EditorPage.qml', 'SmoothCursor.qml',
}

LEGACY_CONTEXT_PATHS = {
    'apps/Linux_qt/src/document_handler.rs',
}

LEGACY_CONTEXT_KEYWORDS = [
    '已删除', 'deleted', 'legacy', '不得恢复', 'must not restore', '废弃', 'deprecated',
]

# 禁止在文档中出现的旧结论/旧路线表述
# 除非在 AGENTS.md 中（作为"禁止规则"说明）或在包含 legacy/deleted 关键词的上下文中
FORBIDDEN_PHRASES = [
    '静态正文永远完整绘制、禁止 hidden range',  # 旧结论，已被动画机制取代
    'DocumentHandler',  # 已删除，不得恢复
    'useSujianEditorItem',  # 已删除的开关
    'SUJIAN_DESKTOP_USE_SUJIAN_EDITOR',  # 已删除的环境变量
]

# 禁止在代码中出现的旧路线模式
FORBIDDEN_CODE_PATTERNS = {
    '.qml': [
        'DocumentHandler',  # 已删除
        'SmoothCursor',  # 已删除
        'EditorPage.qml',  # 已删除
        'useSujianEditorItem',  # 已删除的开关
        'SUJIAN_DESKTOP_USE_SUJIAN_EDITOR',  # 已删除的环境变量
    ],
    '.rs': [
        'document_handler',  # 已删除
        'use_sujian_editor_item',  # 已删除的开关
    ],
}
FORBIDDEN_CODE_REGEXES = {
    ext: [(symbol, re.compile(r'(?<!\w)' + re.escape(symbol) + r'(?!\w)'))
          for symbol in symbols]
    for ext, symbols in FORBIDDEN_CODE_PATTERNS.items()
}

# 检查脚本自身白名单：这些文件是验证禁止模式的代码，不是使用禁止模式的代码
FORBIDDEN_CODE_PATTERN_WHITELIST_PATHS = {
    'apps/Linux_qt/tests/qml_static_check.rs',  # 验证 document_handler 不存在的检查脚本
    'tools/check_doc_links.py',  # 本脚本自身
    'tools/test_check_doc_links.py',  # 本脚本的测试
}

def is_legacy_context(md_filename, line_text):
    """Check if the context allows legacy file references.

    Condition A: the markdown file is AGENTS.md.
    Condition B: the same line contains a legacy/deleted keyword (case-insensitive).
    """
    if os.path.basename(md_filename) == 'AGENTS.md':
        return True
    line_lower = line_text.lower()
    for kw in LEGACY_CONTEXT_KEYWORDS:
        if kw.lower() in line_lower:
            return True
    return False

WHITELIST_LINKS = set()

def clean_extracted_path(path):
    # Strip any trailing punctuation that might be part of markdown or sentences
    path = path.strip().rstrip(".,;:!?`\"')]*")
    if path.startswith("`") or path.startswith("'"):
        path = path[1:]
    return path

def check_links(repo_root=None):
    repo_root = os.path.abspath(
        repo_root if repo_root is not None else os.path.join(os.path.dirname(__file__), "..")
    )
    print(f"Repository Root: {repo_root}")
    
    broken_count = 0
    checked_links_count = 0
    checked_paths_count = 0
    checked_files_count = 0
    forbidden_phrase_count = 0
    forbidden_code_pattern_count = 0
    
    exclude_dirs = {
        ".git", "target", "build", ".gradle", ".idea", "node_modules", 
        "app-meta", "backups", ".codeartsdoer", ".hermes", ".opencode", ".pi", "logs"
    }

    def first_party_walk():
        for root, dirs, files in os.walk(repo_root):
            dirs[:] = [
                d for d in dirs
                if d not in exclude_dirs and not (root == repo_root and d == 'third_party')
            ]
            yield root, dirs, files
    
    # Pre-build a set of all files, directories, and basenames in the repo for fast lookup
    all_repo_paths = set()
    all_repo_basenames = set()
    for root, dirs, files in first_party_walk():
        for file in files:
            full_p = os.path.join(root, file)
            rel_p = os.path.relpath(full_p, repo_root)
            all_repo_paths.add(rel_p.replace(os.sep, '/'))
            all_repo_basenames.add(file)
        for d in dirs:
            full_p = os.path.join(root, d)
            rel_p = os.path.relpath(full_p, repo_root)
            all_repo_paths.add(rel_p.replace(os.sep, '/'))
            
    # Iterate over markdown files
    for root, dirs, files in first_party_walk():
        
        for file in files:
            if not file.endswith(".md"):
                continue
                
            md_path = os.path.join(root, file)
            rel_md_path = os.path.relpath(md_path, repo_root).replace(os.sep, '/')
            non_repo_filenames = NON_REPO_FILENAMES_BY_DOC.get(rel_md_path, ())
            
            with open(md_path, "r", encoding="utf-8", errors="ignore") as f:
                content = f.read()
                
            # Strip fenced code blocks to avoid false positives in code snippets/scripts
            content_no_code = re.sub(r'```.*?```', '', content, flags=re.DOTALL)
            
            # Strip HTML comments to avoid checking placeholder links
            content_no_code = re.sub(r'<!--.*?-->', '', content_no_code, flags=re.DOTALL)
            
            # 1. Check standard markdown links [text](link)
            matches = LINK_REGEX.findall(content_no_code)
            for text, link in matches:
                link = link.removeprefix('<').removesuffix('>')
                if link.startswith(("//", "#")):
                    continue
                scheme = LINK_SCHEME_PATTERN.match(link)
                is_file_uri = link.startswith("file:///")
                if scheme and not is_file_uri:
                    continue
                if link in WHITELIST_LINKS:
                    continue
                    
                checked_links_count += 1
                clean_link = urllib.parse.unquote(re.split(r'[?#]', link, maxsplit=1)[0])
                
                if clean_link.startswith("file:///home/xiwei/xiezuoruanjian/"):
                    rel_part = clean_link.removeprefix("file:///home/xiwei/xiezuoruanjian/")
                    target_path = os.path.join(repo_root, rel_part)
                elif is_file_uri:
                    target_path = clean_link.removeprefix("file://")
                    if os.name == 'nt':
                        target_path = target_path[1:]
                else:
                    target_path = os.path.join(root, clean_link)
                
                target_path = os.path.abspath(target_path)
                in_repo = target_path == repo_root or target_path.startswith(repo_root + os.sep)
                if is_file_uri and not in_repo:
                    continue
                if not in_repo or not os.path.exists(target_path):
                    print(f"Broken link in {rel_md_path}:")
                    print(f"  Text: '{text}'")
                    print(f"  Link: '{link}'")
                    print(f"  Resolved path: {target_path}")
                    print()
                    broken_count += 1

            # Links were handled above. Don't treat labels, external URLs, or
            # the basename of an already checked path as separate references.
            prose = LINK_REGEX.sub(" ", content_no_code)
            prose = EXTERNAL_URL_PATTERN.sub(" ", prose)
            
            # 2. Scan for plain text paths (e.g. apps/Linux_qt) — line-by-line for context
            for line in prose.split('\n'):
                path_matches = PATH_PATTERN.findall(line)
                for p_match in path_matches:
                    p_match = clean_extracted_path(p_match)
                    # Ignore files/folders that don't match the regex after cleaning
                    if not p_match or '/' not in p_match:
                        continue
                    
                    # Check whitelist
                    if p_match in WHITELIST_PATHS or p_match.rstrip('/') in WHITELIST_PATHS:
                        continue
                    
                    # Legacy context check
                    if (p_match.rstrip('/') in LEGACY_CONTEXT_PATHS
                            or os.path.basename(p_match) in LEGACY_CONTEXT_FILENAMES):
                        if is_legacy_context(rel_md_path, line):
                            continue
                        # else: fall through to report error
                    
                    checked_paths_count += 1
                    # Check if it exists in our pre-built set
                    normalized_path = p_match.replace('\\', '/').rstrip('/')
                    doc_path = os.path.relpath(os.path.join(root, normalized_path), repo_root)
                    candidates = {doc_path.replace(os.sep, '/')}
                    if not normalized_path.startswith(('./', '../')):
                        candidates.add(normalized_path)
                    found = not candidates.isdisjoint(all_repo_paths) or any(
                        (candidate == 'third_party' or candidate.startswith('third_party/'))
                        and os.path.exists(os.path.join(repo_root, candidate))
                        for candidate in candidates
                    )
                    if not found and '*' in normalized_path:
                        found = any(
                            fnmatchcase(path, candidate)
                            for candidate in candidates
                            for path in all_repo_paths
                        )
                    if not found:
                        print(f"Broken path reference in {rel_md_path}:")
                        print(f"  Reference: '{p_match}'")
                        print(f"  Expected repo path: {normalized_path}")
                        print()
                        broken_count += 1
                    
            # 3. Scan for filenames (e.g. desktop_ime_notes.md) — line-by-line for context
            for line in prose.split('\n'):
                file_matches = FILE_PATTERN.findall(PATH_PATTERN.sub(" ", line))
                for f_match in file_matches:
                    f_match = clean_extracted_path(f_match)
                    if not f_match:
                        continue
                    
                    # If it's a full path, it was already handled by PATH_PATTERN
                    if '/' in f_match or '\\' in f_match:
                        continue
                    
                    # Check whitelist
                    if f_match in WHITELIST_FILENAMES or f_match in non_repo_filenames:
                        continue
                    
                    # Legacy context check
                    if f_match in LEGACY_CONTEXT_FILENAMES:
                        if is_legacy_context(rel_md_path, line):
                            continue
                        # else: fall through to report error
                    
                    checked_files_count += 1
                    # Check if this filename exists anywhere in the repository
                    if f_match not in all_repo_basenames:
                        print(f"Broken filename reference in {rel_md_path}:")
                        print(f"  Reference: '{f_match}'")
                        print()
                        broken_count += 1

    # 4. Scan all .md files for FORBIDDEN_PHRASES (excluding AGENTS.md and legacy context)
    for root, dirs, files in first_party_walk():
        
        for file in files:
            if not file.endswith(".md"):
                continue
                
            md_path = os.path.join(root, file)
            rel_md_path = os.path.relpath(md_path, repo_root)
            
            with open(md_path, "r", encoding="utf-8", errors="ignore") as f:
                content = f.read()
            
            # Strip fenced code blocks to avoid false positives in code snippets/scripts
            content_no_code = re.sub(r'```.*?```', '', content, flags=re.DOTALL)
            # Strip HTML comments
            content_no_code = re.sub(r'<!--.*?-->', '', content_no_code, flags=re.DOTALL)
            
            for line in content_no_code.split('\n'):
                for phrase in FORBIDDEN_PHRASES:
                    if phrase in line:
                        # Allow in AGENTS.md (as "forbidden rule" documentation)
                        if os.path.basename(rel_md_path) == 'AGENTS.md':
                            continue
                        # Allow if line contains legacy/deleted keyword
                        if is_legacy_context(rel_md_path, line):
                            continue
                        forbidden_phrase_count += 1
                        print(f"Forbidden phrase in {rel_md_path}:")
                        print(f"  Phrase: '{phrase}'")
                        print(f"  Line: '{line.strip()}'")
                        print()

    # 5. Scan all .qml and .rs files for FORBIDDEN_CODE_PATTERNS
    for root, dirs, files in first_party_walk():
        
        for file in files:
            ext = os.path.splitext(file)[1]
            if ext not in FORBIDDEN_CODE_PATTERNS:
                continue
            
            code_path = os.path.join(root, file)
            rel_code_path = os.path.relpath(code_path, repo_root)
            
            # 跳过检查脚本自身（验证禁止模式的代码，不是使用禁止模式的代码）
            normalized_code_path = rel_code_path.replace(os.sep, '/')
            if normalized_code_path in FORBIDDEN_CODE_PATTERN_WHITELIST_PATHS:
                continue
            
            with open(code_path, "r", encoding="utf-8", errors="ignore") as f:
                content = f.read()
            
            patterns = FORBIDDEN_CODE_REGEXES[ext]
            for line_no, line in enumerate(content.split('\n'), 1):
                for pattern, matcher in patterns:
                    if matcher.search(line):
                        # Skip if it's a comment explaining the deletion/legacy status
                        line_stripped = line.strip()
                        # Allow lines that are comments explaining the forbidden pattern
                        # (e.g. "// document_handler is deleted" or "# DocumentHandler is legacy")
                        if line_stripped.startswith('//') or line_stripped.startswith('#'):
                            # Check if the line contains a legacy/deleted keyword
                            line_lower = line.lower()
                            for kw in LEGACY_CONTEXT_KEYWORDS:
                                if kw.lower() in line_lower:
                                    break
                            else:
                                # No legacy keyword found in comment — still report
                                pass
                            # If legacy keyword found in comment, skip reporting
                            if any(kw.lower() in line.lower() for kw in LEGACY_CONTEXT_KEYWORDS):
                                continue
                        forbidden_code_pattern_count += 1
                        print(f"Forbidden code pattern in {rel_code_path}:{line_no}:")
                        print(f"  Pattern: '{pattern}'")
                        print(f"  Line: '{line.strip()}'")
                        print()

    total_issues = broken_count + forbidden_phrase_count + forbidden_code_pattern_count

    print(f"Scan complete:")
    print(f"  - Standard markdown links checked: {checked_links_count}")
    print(f"  - Plain text paths checked: {checked_paths_count}")
    print(f"  - Plain text filenames checked: {checked_files_count}")
    print(f"  - Forbidden phrases found: {forbidden_phrase_count}")
    print(f"  - Forbidden code patterns found: {forbidden_code_pattern_count}")
    
    if total_issues > 0:
        print(f"\nFound {total_issues} issue(s) ({broken_count} broken, {forbidden_phrase_count} forbidden phrases, {forbidden_code_pattern_count} forbidden code patterns)!")
        sys.exit(1)
    else:
        print("\nAll repository-internal documentation links and references are valid!")
        sys.exit(0)

if __name__ == "__main__":
    check_links()
