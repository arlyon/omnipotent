import { readdir, readlink, symlink } from 'node:fs/promises';

// Serve Next's static export alongside the existing CAD and research directories.
// Never replace a project file or link belonging to another build.
for (const name of await readdir('out')) {
  const target = `../web/docs/out/${name}`;
  const link = `../../docs/${name}`;
  try {
    await symlink(target, link);
  } catch (error) {
    if (error.code !== 'EEXIST' || await readlink(link) !== target) throw error;
  }
}
