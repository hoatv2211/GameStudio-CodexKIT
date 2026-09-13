import { useMemo, useState } from 'react';
import { Button } from '@fluentui/react-components';
import {
  ChevronDown16Regular,
  ChevronRight16Regular,
  Document16Regular,
  Folder16Regular,
  FolderOpen16Regular,
} from '@fluentui/react-icons';
import type { FileEntry } from '../studio/contextTypes';

interface TreeNode extends FileEntry {
  name: string;
  children: TreeNode[];
}

export interface ProjectFileTreeProps {
  files: FileEntry[];
  selectedPath: string | null;
  onSelect: (file: FileEntry) => void;
}

function buildTree(files: FileEntry[]): TreeNode[] {
  const root: TreeNode = { name: '', path: '', size: 0, directory: true, binary: false, children: [] };
  const nodes = new Map<string, TreeNode>([['', root]]);

  for (const entry of files.slice(0, 500)) {
    const parts = entry.path.split('/').filter(Boolean);
    let parent = root;
    parts.forEach((name, index) => {
      const path = parts.slice(0, index + 1).join('/');
      let node = nodes.get(path);
      if (!node) {
        node = {
          name,
          path,
          size: index === parts.length - 1 ? entry.size : 0,
          directory: index < parts.length - 1 || entry.directory,
          binary: index === parts.length - 1 && entry.binary,
          children: [],
        };
        nodes.set(path, node);
        parent.children.push(node);
      } else if (index === parts.length - 1) {
        node.size = entry.size;
        node.directory = entry.directory;
        node.binary = entry.binary;
      }
      parent = node;
    });
  }

  const sort = (items: TreeNode[]): TreeNode[] => items
    .sort((left, right) => Number(right.directory) - Number(left.directory) || left.name.localeCompare(right.name))
    .map((item) => ({ ...item, children: sort(item.children) }));
  return sort(root.children);
}

export function ProjectFileTree({ files, selectedPath, onSelect }: ProjectFileTreeProps) {
  const tree = useMemo(() => buildTree(files), [files]);
  const [expanded, setExpanded] = useState<Set<string>>(() => new Set());

  function toggle(path: string) {
    setExpanded((current) => {
      const next = new Set(current);
      if (next.has(path)) next.delete(path); else next.add(path);
      return next;
    });
  }

  function renderNodes(nodes: TreeNode[], level: number): JSX.Element[] {
    return nodes.map((node) => {
      const open = expanded.has(node.path);
      return (
        <li className="file-tree-node" key={node.path}>
          <Button
            appearance="subtle"
            size="small"
            className={`file-tree-button ${selectedPath === node.path ? 'is-selected' : ''}`}
            style={{ paddingInlineStart: `${8 + level * 14}px` }}
            aria-expanded={node.directory ? open : undefined}
            icon={node.directory
              ? <>{open ? <ChevronDown16Regular /> : <ChevronRight16Regular />}{open ? <FolderOpen16Regular /> : <Folder16Regular />}</>
              : <Document16Regular />}
            onClick={() => node.directory ? toggle(node.path) : onSelect(node)}
          >
            {node.name}
          </Button>
          {node.directory && open && node.children.length > 0 && (
            <ul className="file-tree-level">{renderNodes(node.children, level + 1)}</ul>
          )}
        </li>
      );
    });
  }

  return <ul className="project-file-tree">{renderNodes(tree, 0)}</ul>;
}
