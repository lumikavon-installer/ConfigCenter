import fs from 'node:fs';
import path from 'node:path';

const prototypeDir = path.dirname(new URL(import.meta.url).pathname.replace(/^\/(.:)/, '$1'));
const docsDir = path.dirname(prototypeDir);
const workspaceDir = path.dirname(docsDir);
const html = fs.readFileSync(path.join(prototypeDir, 'index.html'), 'utf8');
const ids = [...html.matchAll(/\bid="([^"]+)"/g)].map(match => match[1]);
const duplicateIds = [...new Set(ids.filter((id, index) => ids.indexOf(id) !== index))];
const refs = [...html.matchAll(/(?:href|src)="([^"#][^"]*)"/g)]
  .map(match => match[1])
  .filter(ref => !ref.includes('://'));
const missingPrototypeRefs = refs.filter(ref => !fs.existsSync(path.join(prototypeDir, ref)));
function walkMarkdown(dir) {
  if (!fs.existsSync(dir)) return [];
  return fs.readdirSync(dir, {withFileTypes: true}).flatMap(entry => {
    const item = path.join(dir, entry.name);
    if (entry.isDirectory()) return walkMarkdown(item);
    return entry.isFile() && entry.name.endsWith('.md') ? [item] : [];
  });
}

const markdownFiles = [
  ...walkMarkdown(docsDir),
  ...walkMarkdown(path.join(workspaceDir, '.agents', 'skills'))
];
const missingMarkdownRefs = [];
const missingInlineProjectPaths = [];

for (const file of markdownFiles) {
  const source = fs.readFileSync(file, 'utf8');
  for (const match of source.matchAll(/\[[^\]]+\]\((?!https?:|#)([^)#]+)(?:#[^)]+)?\)/g)) {
    const target = decodeURIComponent(match[1]);
    if (!fs.existsSync(path.resolve(path.dirname(file), target))) missingMarkdownRefs.push(`${path.relative(workspaceDir, file)} -> ${target}`);
  }
  for (const match of source.matchAll(/`((?:\/?docs|\.agents)\/[^`\s]+)`/g)) {
    const target = match[1].replace(/^\//, '');
    if (!fs.existsSync(path.resolve(workspaceDir, target))) missingInlineProjectPaths.push(`${path.relative(workspaceDir, file)} -> ${target}`);
  }
}

const restDoc = fs.readFileSync(path.join(docsDir, '04-rest-api.md'), 'utf8');
const scopeSection = restDoc.slice(restDoc.indexOf('## 2. Scope'), restDoc.indexOf('## 3. 资源接口'));
const operationSection = restDoc.slice(restDoc.indexOf('## 3. 资源接口'));
const declaredScopes = [...scopeSection.matchAll(/\| `([a-z]+:[a-z]+)` \|/g)].map(match => match[1]);
const usedScopes = [...new Set([...operationSection.matchAll(/`([a-z]+:[a-z]+)`/g)].map(match => match[1]))];
const undeclaredRestScopes = usedScopes.filter(scope => !declaredScopes.includes(scope));

const skillDoc = fs.readFileSync(path.join(docsDir, '05-skill-design.md'), 'utf8');
const mcpDoc = fs.readFileSync(path.join(docsDir, '06-mcp-design.md'), 'utf8');
const skillRouting = skillDoc.slice(skillDoc.indexOf('## 4. 操作路由'), skillDoc.indexOf('## 5. 安全规则'));
const skillMcpOperations = [...new Set([...skillRouting.matchAll(/`([a-z]+(?:_[a-z]+)+)`/g)].map(match => match[1]))];
const declaredMcpOperations = [...new Set([...mcpDoc.matchAll(/\| `([a-z][a-z0-9_]+)` \|/g)].map(match => match[1]))];
const missingSkillMcpOperations = skillMcpOperations.filter(operation => !declaredMcpOperations.includes(operation));
const restSectionOrderValid = restDoc.indexOf('### 3.5 接口与健康') < restDoc.indexOf('### 3.6 Operation 安全矩阵');

const result = {
  htmlBytes: Buffer.byteLength(html),
  ids: ids.length,
  duplicateIds,
  localPrototypeRefs: refs,
  missingPrototypeRefs,
  markdownFiles: markdownFiles.length,
  missingMarkdownRefs,
  missingInlineProjectPaths,
  declaredRestScopes: declaredScopes,
  undeclaredRestScopes,
  skillMcpOperations,
  missingSkillMcpOperations,
  restSectionOrderValid
};

console.log(JSON.stringify(result, null, 2));
if (duplicateIds.length || missingPrototypeRefs.length || missingMarkdownRefs.length || missingInlineProjectPaths.length || undeclaredRestScopes.length || missingSkillMcpOperations.length || !restSectionOrderValid) process.exitCode = 1;
