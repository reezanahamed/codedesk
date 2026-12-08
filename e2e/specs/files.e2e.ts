import { unlinkSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { $, expect } from '@wdio/globals'
import { closeAllTabs, openRecent, treeItem } from '../support/app.ts'
import {
  PROJECT_NAME,
  PROJECT_SUBFOLDER,
  REPO_FILE,
  REPO_NAME,
  sandbox,
} from '../support/sandbox.ts'

const viewer = () => $('section[aria-label="Viewer"]')
const viewerText = () => viewer().$('.cm-content')

describe('file panel and viewer', () => {
  beforeEach(closeAllTabs)

  it('shows a file in the viewer and follows its changes', async () => {
    const readme = join(sandbox().project, 'README.md')
    await openRecent(PROJECT_NAME)
    await treeItem('README.md').click()
    // The path inside the folder.
    await expect(viewer().$('.path')).toHaveText('README.md')
    await expect(viewerText()).toHaveText('README.md', { containing: true })

    writeFileSync(readme, 'changed by e2e\n')
    await expect(viewerText()).toHaveText('changed by e2e', { containing: true })

    await viewer().$('button[aria-label="Close viewer"]').click()
    await expect(viewer()).not.toBeDisplayed()
  })

  it('opens folders and follows files made and deleted outside', async () => {
    const { name, file } = PROJECT_SUBFOLDER
    await openRecent(PROJECT_NAME)
    await treeItem(`${name}/`).click()
    await expect(treeItem(file)).toBeDisplayed()
    await treeItem(`${name}/`).click()
    await expect(treeItem(file)).not.toBeExisting()

    const outside = join(sandbox().project, 'made-outside.txt')
    writeFileSync(outside, 'hello\n')
    await expect(treeItem('made-outside.txt')).toBeDisplayed()
    unlinkSync(outside)
    await expect(treeItem('made-outside.txt')).not.toBeExisting()
  })

  it('marks changed and new files of a git repository', async () => {
    const { repo } = sandbox()
    await openRecent(REPO_NAME)
    await expect(treeItem(REPO_FILE)).toBeDisplayed()
    await expect(treeItem(REPO_FILE).$('.badge')).not.toBeExisting()

    writeFileSync(join(repo, REPO_FILE), 'second\n')
    await expect(treeItem(REPO_FILE).$('.badge.mark-M')).toBeDisplayed()
    writeFileSync(join(repo, 'new.txt'), 'new\n')
    await expect(treeItem('new.txt').$('.badge.mark-U')).toBeDisplayed()
  })
})
