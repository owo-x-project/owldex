// owldex-test: claude-code.statusline-url
import type { On } from 'claude-code'
import { expect, test } from 'claude-code/testing'
import { daemonPath } from '../hooks/statusline'

const STATUS_LINE = {
  plugin: 'owldex',
  component: 'StatusLine',
  surface: 'terminal',
  props: { text: null, isManaged: false, isWorking: false, maxRows: 5, columns: 120 },
} as const

/** git の答えと daemon.json を、エンジンの代わりに返す。 */
const seed = (on: On, gitDir: string, daemon: string | undefined) => {
  on('session.start', (_, e) => ({ cwd: e.cwd }))
  on('session.root', () => ({ value: '/repo/wt' }))
  on('clock.every', () => ({ value: undefined }))
  on('process.run', () => ({
    value: { exitCode: 0, stdout: `/repo/.git\n${gitDir}\n/repo/wt\n`, stderr: '', isStdoutTruncated: false, isStderrTruncated: false },
  }))
  on('fs.read', (_, e) => {
    if (e.path === '/repo/wt/docs/owldex.toml') return { value: '' }
    if (daemon === undefined || e.path !== daemonPath('/repo/.git')) {
      throw new Error('ENOENT')
    }
    return { value: daemon }
  })
  on('ui.render', ($, e) => {
    const { Text } = $.ui.resolve(e)
    return <Text>engine</Text>
  })
}

test('メインの worktree では UI の入口の URL を出す', async ($, on) => {
  seed(on, '/repo/.git', '{"port":37449,"pid":1}')
  await $.session.start({ cwd: '/repo/wt', surface: 'terminal', isInteractive: true })

  const ui = await $.ui.mount(STATUS_LINE)
  const link = await ui.find({ type: 'Link' })
  expect(link?.props.href).toBe('http://127.0.0.1:37449/')
  await ui.unmount()
})

test('ほかの worktree では URL に worktree の名前を付ける', async ($, on) => {
  seed(on, '/repo/.git/worktrees/feat-a', '{"port":37449,"pid":1}')
  await $.session.start({ cwd: '/repo/wt', surface: 'terminal', isInteractive: true })

  const ui = await $.ui.mount(STATUS_LINE)
  const link = await ui.find({ type: 'Link' })
  expect(link?.props.href).toBe('http://127.0.0.1:37449/w/feat-a/')
  await ui.unmount()
})

test('常駐プロセスが動いていなければ何も足さない', async ($, on) => {
  seed(on, '/repo/.git', undefined)
  await $.session.start({ cwd: '/repo/wt', surface: 'terminal', isInteractive: true })

  const ui = await $.ui.mount(STATUS_LINE)
  expect(await ui.find({ type: 'Link' })).toBeUndefined()
  expect((await ui.find({ type: 'Text' }))?.text).toBe('engine')
  await ui.unmount()
})
