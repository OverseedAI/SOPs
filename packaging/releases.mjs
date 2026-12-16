import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { homedir, tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { verifyApple } from './apple.mjs'

const repo = 'OverseedAI/SOPs'
const origin = 'https://github.com/' + repo
const read = path => readFileSync(path, 'utf8').trim()
const json = path => JSON.parse(read(path))
const writeJson = (path, data) => writeFileSync(path, JSON.stringify(data, null, 2) + '\n')
const sha256 = path => createHash('sha256').update(readFileSync(path)).digest('hex')
const cmd = (tool, args, options = {}) => execFileSync(tool, args, {encoding:'utf8', ...options})?.trim() ?? ''
const version = json('package.json').version
const config = json('src-tauri/tauri.conf.json')
const tag = 'v' + version
const prerelease = version.includes('-')
const notes = 'docs/releases/' + version + '.md'
const image = 'sops-verify-packages'
const mac = 'SOPs-universal.app.tar.gz'
const windows = 'SOPs-x86_64-setup.exe'
const targets = {
  'darwin-aarch64':mac,
  'darwin-x86_64':mac,
  'windows-x86_64':windows,
  'linux-aarch64':'SOPs-aarch64.AppImage',
  'linux-x86_64':'SOPs-x86_64.AppImage',
}
const packages = [...new Set(Object.values(targets))]

function parts(value) {
  if (!/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)(-preview\.[1-9]\d*)?$/.test(value)) {
    throw Error('Use a version like 1.2.3 or 1.2.3-preview.1.')
  }
  const [base, preview] = value.split('-preview.')
  const numbers = base.split('.').map(Number)
  if (preview) numbers.push(Number(preview))
  if (!numbers.every(Number.isSafeInteger)) throw Error('Invalid version number.')
  if (!preview) numbers.push(Infinity)
  return numbers
}

export function compareVersions(a, b) {
  const left = parts(a), right = parts(b)
  const i = left.findIndex((n, j) => n !== right[j])
  return i === -1 ? 0 : left[i] > right[i] ? 1 : -1
}

export function destinations(next, previous) {
  const preview = next.includes('-')
  if (preview && previous.stable && compareVersions(next, previous.stable.version) < 0) {
    throw Error('A newer stable release already exists.')
  }
  const feeds = []
  for (const name of preview ? ['preview'] : ['stable','preview']) {
    const current = previous[name]
    const order = current ? compareVersions(next, current.version) : 1
    if (order > 0) feeds.push(name)
    if (order < 0 && (preview || name === 'stable')) throw Error('A newer release is already on ' + name + '.')
  }
  return feeds
}

function checkVersions(app) {
  parts(version)
  const cargo = jsonFromCommand('cargo', ['metadata', '--locked', '--format-version', '1', '--no-deps'])
  const plist = cmd('/usr/bin/plutil', ['-extract','CFBundleShortVersionString','raw','-o','-',join(app,'Contents/Info.plist')])
  if ([plist, config.version, ...cargo.packages.map(pkg => pkg.version)].some(v => v !== version)) {
    throw Error('Use the same version for the Rust workspace, desktop app, Mac bundle and package.json.')
  }
  if (!read(notes)) throw Error('Provide short release notes for ' + tag + '.')
}

function jsonFromCommand(tool, args) {
  return JSON.parse(cmd(tool, args))
}

function collect(root, assets) {
  const copy = (from, to) => copyFileSync(join(root, from), join(assets, to))
  const stem = 'SOPs_' + version + '_'
  copy('macos/' + stem + 'universal.dmg', 'SOPs-universal.dmg')
  cmd('/usr/bin/tar', ['-czf', join(assets, mac), '-C', join(root,'macos'), 'SOPs.app'],
    {env:{...process.env, COPYFILE_DISABLE:'1'}})
  copy('windows/packages/' + stem + 'x64-setup.exe', windows)
  for (const [dir, cpu, deb, appImage] of [['x64','x86_64','amd64','amd64'],['arm64','aarch64','arm64','aarch64']]) {
    const source = 'linux-' + dir + '/packages/'
    copy(source + stem + appImage + '.AppImage','SOPs-' + cpu + '.AppImage')
    copy(source + stem + deb + '.deb','SOPs-' + deb + '.deb')
    copy(source + 'SOPs-' + version + '-1.' + cpu + '.rpm','SOPs-' + cpu + '.rpm')
  }
}

function withVerifier(assets) {
  const id = cmd('docker', ['build','-q','-t', image, '-f', 'packaging/verify.Dockerfile', 'packaging'])
  return (...args) => cmd('docker', ['run','--rm','--network','none','--read-only',
    '--tmpfs','/tmp','-v', assets + ':/assets:ro', id, ...args])
}

function verifyPublishers(root, assets, verify) {
  verifyApple(join(root,'macos/SOPs.app'), join(assets,'SOPs-universal.dmg'))
  const report = verify('osslsigncode', 'verify', '-CAfile', '/etc/ssl/certs/ca-certificates.crt', '-in', windows)
  const subject = report.split('\n').find(line => /Subject\s*:/.test(line))
  if (!subject || !/\/O=Overseed AI Inc\.?(\/|$)/i.test(subject)) {
    throw Error('The Windows installer must carry a verified Overseed AI Inc. publisher signature.')
  }
}

export function checkWindowsInstaller(file) {
  const bytes = readFileSync(file)
  for (const [name, expected] of [['ProductName','SOPs'],['ProductVersion',version],['FileVersion',version]]) {
    const start = bytes.indexOf(Buffer.from(name + '\0','utf16le'))
    if (start === -1) throw Error('Missing Windows installer ' + name)
    const value = (start + (name.length + 1) * 2 + 3) & ~3
    if (!bytes.subarray(value,value + (expected.length + 1) * 2).equals(Buffer.from(expected + '\0','utf16le'))) {
      throw Error('Unexpected Windows installer ' + name)
    }
  }
}

function checkPackages(verify, assets) {
  checkWindowsInstaller(join(assets,windows))
  for (const [arch,cpu] of [['amd64','x86_64'],['arm64','aarch64']]) {
    const deb = verify('dpkg-deb','--show','--showformat=${Version} ${Architecture}','SOPs-' + arch + '.deb')
    const rpm = verify('rpm','--dbpath','/tmp/metadata','-qp','--queryformat','%{VERSION} %{ARCH}','SOPs-' + cpu + '.rpm')
    const expected = version.replace('-preview.', '~preview.')
    if (deb !== expected + ' ' + arch || rpm !== expected + ' ' + cpu) throw Error('Unexpected Linux package version or architecture for ' + cpu)
    const appImage = verify('file','-b','SOPs-' + cpu + '.AppImage')
    if (!appImage.toLowerCase().includes(cpu.replace('_','-'))) throw Error('Unexpected AppImage architecture for ' + cpu)
  }
  if (!verify('file','-b',windows).includes('Nullsoft')) throw Error('Expected a Windows NSIS installer.')
}

function sign(assets, key, rehearsal, verify) {
  const pub = read(key + '.pub')
  if (!rehearsal && pub !== config.plugins.updater.pubkey) throw Error('Wrong SOPs update key.')
  const signer = join(process.cwd(),'node_modules/.bin/tauri')
  for (const name of packages) {
    const file = join(assets,name)
    const env = {...process.env, TAURI_SIGNING_PRIVATE_KEY_PASSWORD:rehearsal ? '' : process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ?? ''}
    delete env.TAURI_SIGNING_PRIVATE_KEY
    cmd(signer, ['signer','sign','-f',key,'--app-version',version,file], {env})
  }
  verifySignatures(assets, pub, verify)
}

function verifySignatures(assets, pub, verify) {
  const keyData = Buffer.from(pub, 'base64').toString().trim().split('\n').at(-1)
  for (const name of packages) {
    const file = join(assets,name)
    const signature = Buffer.from(read(file + '.sig'), 'base64')
    const comment = signature.toString().split('\n')[2]
    if (!comment?.split('\t').includes('version:' + version)) throw Error('Incorrect signed version for ' + name)
    const decoded = file + '.minisig'
    writeFileSync(decoded, signature)
    try {
      verify('minisign','-Vm',name,'-P',keyData)
    } finally {
      rmSync(decoded)
    }
  }
}

function makeFeed(assets, publicationDate = new Date().toISOString()) {
  const platforms = {}
  for (const [target, file] of Object.entries(targets)) {
    platforms[target] = {url:origin + '/releases/download/' + tag + '/' + file,signature:read(join(assets, file + '.sig'))}
  }
  return {version, notes:read(notes), pub_date:publicationDate, platforms}
}

export function downloadGuide(feed) {
  const base = origin + '/releases/download/v' + feed.version + '/'
  const link = (label, name) => '[' + label + '](' + base + name + ')'
  const linux = (cpu, deb) => [
    link('AppImage', 'SOPs-' + cpu + '.AppImage'),
    link('DEB','SOPs-' + deb + '.deb'),
    link('RPM','SOPs-' + cpu + '.rpm')
  ].join(' · ')
  return [
    '## Download SOPs',
    '',
    '| Computer | Download |',
    '| --- | --- |',
    '| Mac · Apple silicon or Intel | ' + link('Mac disk image','SOPs-universal.dmg') + ' |',
    '| Windows · x64 | ' + link('Windows installer',windows) + ' |',
    '| Linux · x64 | ' + linux('x86_64','amd64') + ' |',
    '| Linux · ARM64 | ' + linux('aarch64','arm64') + ' |',
    '',
    'Already using SOPs with updates enabled? Choose **Manage → Check for app updates**. For automatic updates on Linux, choose AppImage and allow it to run as a program. DEB and RPM editions use the system package manager.',
    '',
    '## What’s new',
    '',
    feed.notes,
    '',
    link('Verify the downloads with SHA-256 checksums','SHA256SUMS')
  ].join('\n')
}

function prepare(root, rehearsal) {
  const app = join(root,'macos/SOPs.app')
  checkVersions(app)
  const ready = join(root, (rehearsal ? 'rehearsal-' : 'release-') + version)
  if (existsSync(ready)) throw Error('Review the existing staged files or choose a new output folder.')
  const stage = mkdtempSync(join(root,'.assembling-'))
  try {
    assemble(root, stage, rehearsal)
    renameSync(stage, ready)
  } catch (error) {
    rmSync(stage, {recursive:true,force:true})
    throw error
  }
  console.log(rehearsal ? 'Verified with a temporary key. This rehearsal cannot be published.' : 'Signed and verified for review.', ready)
}

function assemble(root, stage, rehearsal) {
  const assets = join(stage, 'assets')
  mkdirSync(assets)
  collect(root, assets)
  const verify = withVerifier(assets)
  checkPackages(verify, assets)
  if (!rehearsal) verifyPublishers(root, assets, verify)
  const temp = mkdtempSync(join(stage,'temporary-'))
  try {
    const key = rehearsal ? join(temp,'test.key') : process.env.SOPS_UPDATE_KEY_PATH || join(homedir(),'.tauri/sops-updater.key')
    if (rehearsal) {
      cmd('node_modules/.bin/tauri', ['signer','generate','--ci','-p','','-w',key], {stdio:'ignore'})
      copyFileSync(key + '.pub', join(stage,'test.pub'))
    }
    sign(assets, key, rehearsal, verify)
  } finally {
    rmSync(temp,{recursive:true,force:true})
  }
  const feed = makeFeed(assets)
  writeJson(join(assets,'latest.json'), feed)
  writeFileSync(join(stage,'release-notes.md'), downloadGuide(feed) + '\n')
  const hashes = readdirSync(assets).sort().map(file => sha256(join(assets,file)) + '  ' + file)
  writeFileSync(join(assets,'SHA256SUMS'), hashes.join('\n') + '\n')
  const head = cmd('git',['rev-parse','HEAD'])
  writeJson(join(stage,'stage.json'), {head, version, rehearsal, checksum:sha256(join(assets,'SHA256SUMS'))})
}

function releaseFiles(root, stage) {
  const build = json(join(stage, 'stage.json'))
  const assets = join(stage, 'assets')
  const checksums = join(assets,'SHA256SUMS')
  if (build.rehearsal !== false || build.version !== version || build.head !== cmd('git',['rev-parse','HEAD'])
      || sha256(checksums) !== build.checksum) throw Error('Stage a signed build at this commit first.')
  const files = readdirSync(assets).filter(v => v !== 'SHA256SUMS').sort()
  const hashes = files.map(file => sha256(join(assets,file)) + '  ' + file)
  if (read(checksums) !== hashes.join('\n')) throw Error('The staged files changed. Prepare a new release.')
  const feed = json(join(assets,'latest.json'))
  if (JSON.stringify(feed) !== JSON.stringify(makeFeed(assets, feed.pub_date))) throw Error('The release information changed.')
  if (read(join(stage,'release-notes.md')) !== downloadGuide(feed)) throw Error('The staged download guide changed.')
  const verify = withVerifier(assets)
  verifyPublishers(root, assets, verify)
  verifySignatures(assets, config.plugins.updater.pubkey, verify)
  return {head:build.head, files:[...files,'SHA256SUMS'].map(name => join(assets,name)), feed}
}

export function advanceFeeds(directory, feed, remote, upload) {
  const git = (...args) => cmd('git', ['-C', directory, ...args])
  if (readdirSync(directory).length) throw Error('Use an empty release feed directory.')
  git('init','--quiet','-b','updates')
  for (const key of ['user.name','user.email']) git('config',key,cmd('git',['config',key]))
  const ref = 'refs/heads/updates'
  if (git('ls-remote','--heads',remote,ref)) {
    if (feed.version === '0.0.0') throw Error('The update branch is already online.')
    git('fetch','--quiet','--depth=1',remote,ref)
    git('checkout','--quiet','-B','updates','FETCH_HEAD')
  }
  const previous = {}
  for (const name of ['stable','preview']) {
    const path = join(directory,name + '.json')
    if (existsSync(path)) previous[name] = json(path)
  }
  const channels = destinations(feed.version, previous)
  if (!channels.length) throw Error('This version has already been published. Choose a new version.')
  upload()
  for (const name of channels) writeJson(join(directory, name + '.json'), feed)
  git('add','--',...channels.map(name => name + '.json'))
  git('commit','--quiet','-m','Offer SOPs ' + feed.version + ' on ' + channels.join(' and '))
  git('push',remote,'HEAD:' + ref)
}

function publish(root, retry) {
  const stage = join(root, 'release-' + version)
  const {head,files,feed} = releaseFiles(root, stage)
  const remote = origin + '.git'
  const folder = mkdtempSync(join(stage, 'feed-'))
  try {
    advanceFeeds(folder, feed, remote, () => {
      if (!retry) {
        if (cmd('git',['ls-remote',remote,'refs/tags/' + tag])) throw Error('The release tag already exists.')
        cmd('gh', ['release','create',tag,'--repo',repo,'--target',head,'--title','SOPs ' + version,
          '--notes',downloadGuide(feed),...(prerelease ? ['--prerelease','--latest=false'] : ['--latest']), ...files])
      }
      const release = jsonFromCommand('gh',['api','repos/' + repo + '/releases/tags/' + tag])
      if (release.draft || release.prerelease !== prerelease) throw Error('Unexpected release channel or draft.')
      for (const path of files) {
        const asset = release.assets.find(value => value.name === path.split('/').at(-1))
        if (asset?.digest !== 'sha256:' + sha256(path)) throw Error('GitHub asset verification failed for ' + path)
      }
    })
  } finally {
    rmSync(folder,{recursive:true,force:true})
  }
}

function initialize() {
  const folder = mkdtempSync(join(tmpdir(), 'sops-initial-channels-'))
  try {
    const empty = {version:'0.0.0', notes:'No public release yet.', platforms:{}}
    advanceFeeds(folder, empty, origin + '.git', () => {})
  } finally {
    rmSync(folder,{recursive:true,force:true})
  }
}

if (import.meta.main) {
  try {
    const [task, folder] = process.argv.slice(2)
    if (task === 'initialize') initialize()
    else if (!folder) throw Error('Pass the folder containing macos, windows, linux-x64 and linux-arm64.')
    else if (task === 'rehearse' || task === 'stage') prepare(resolve(folder),task === 'rehearse')
    else if (task === 'publish' || task === 'retry-feed') publish(resolve(folder), task === 'retry-feed')
    else throw Error('Choose rehearse, stage, publish or retry-feed.')
  } catch (e) {
    console.error(e.message)
    process.exitCode = 1
  }
}
