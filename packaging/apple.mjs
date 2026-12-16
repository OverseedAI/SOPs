import { execFileSync } from 'node:child_process'
import { X509Certificate } from 'node:crypto'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync } from 'node:fs'
import { userInfo } from 'node:os'
import { join, resolve } from 'node:path'

const publisher = /^Developer ID Application: Overseed AI Inc\.? \(([A-Z0-9]{10})\)$/i
const security = '/usr/bin/security'
const xcrun = '/usr/bin/xcrun'
const codesign = '/usr/bin/codesign'
const version = JSON.parse(readFileSync('package.json')).version

const output = (tool, args) => execFileSync(tool, args, {encoding:'utf8'}).trim()
const run = (tool, args, env = process.env) => execFileSync(tool, args, {stdio:'inherit', env})

export function companyIdentity(identities) {
  const matches = []
  for (const line of identities.split('\n')) {
    const name = line.match(/^\s*\d+\)\s+[A-F0-9]{40}\s+"([^"]+)"/i)?.[1]
    const team = name?.match(publisher)?.[1]
    if (team) matches.push({name, team, profile:'OverseedAI-' + team})
  }
  if (!matches.length) throw Error('No valid Developer ID Application identity for Overseed AI Inc. Install the organization certificate on the Mac that made the signing request.')
  if (matches.length > 1) throw Error('Multiple company identities found. Resolve the duplicate identities in Keychain Access before signing.')
  return matches[0]
}

function identity() {
  return companyIdentity(output(security, ['find-identity', '-v', '-p', 'codesigning']))
}

function importCertificate(file) {
  const certificate = new X509Certificate(readFileSync(file))
  const name = certificate.subject.split('\n').find(v => v.startsWith('CN='))?.slice(3)
  if (!name || !publisher.test(name)) throw Error('Choose the Overseed AI Inc. Developer ID Application certificate from Apple.')
  run(security, ['verify-cert', '-c', file, '-p', 'codeSign'])
  const installed = output(security, ['find-certificate', '-a', '-Z', '-c', name])
  if (!installed.includes(certificate.fingerprint.replaceAll(':', ''))) {
    run(security, ['add-certificates', '-k', join(userInfo().homedir, 'Library/Keychains/login.keychain-db'), file])
  }
}

function check() {
  const selected = identity()
  try {
    execFileSync(xcrun, ['notarytool', 'history', '--keychain-profile', selected.profile, '--output-format', 'json'], {stdio:'ignore'})
  } catch {
    throw Error('Couldn’t verify the company notarization profile. Check your connection or run pnpm signing:setup with an Apple Account that can notarize for the company team.')
  }
  console.log('Verified', selected.name, 'and notarization profile', selected.profile)
  return selected
}

function notarize(file, profile) {
  run(xcrun, ['notarytool', 'submit', file, '--keychain-profile', profile, '--wait'])
}

function staple(file) {
  run(xcrun, ['stapler', 'staple', file])
  run(xcrun, ['stapler', 'validate', file])
}

export function verifyApple(app, dmg) {
  const {team, name} = identity()
  const requirement = [
    'anchor apple generic',
    `certificate leaf[subject.OU] = "${team}"`,
    `certificate leaf[subject.CN] = "${name}"`,
    'certificate leaf[field.1.2.840.113635.100.6.1.13] exists'
  ].join(' and ')
  run(codesign, ['--verify', '--strict', '--deep', '-R=' + requirement + ' and identifier "ai.overseed.sops"', app])
  run(codesign, ['--verify', '--strict', '-R=' + requirement, dmg])
  for (const file of [app, dmg]) run(xcrun, ['stapler', 'validate', file])
  run('/usr/sbin/spctl', ['--assess', '--type', 'execute', app])
}

function build(folder, local) {
  const signer = local ? null : check()
  const destination = resolve(folder, 'macos')
  const app = join(destination, 'SOPs.app')
  const dmg = join(destination, 'SOPs_' + version + '_universal.dmg')
  if (existsSync(app) || existsSync(dmg)) throw Error('Use a fresh output folder for each Mac build.')
  const env = {...process.env}
  for (const key of Object.keys(env)) if (/^(APPLE_|TAURI_SIGNING_)/.test(key)) delete env[key]
  const macOS = {signingIdentity:signer?.name ?? '-', hardenedRuntime:true}
  run('pnpm', ['desktop', '--ci', '--target', 'universal-apple-darwin', '--bundles', local ? 'app,dmg' : 'app',
    '--config', JSON.stringify({bundle:{macOS}}), '--', '--locked'], env)
  const bundle = resolve(env.CARGO_TARGET_DIR || 'target', 'universal-apple-darwin/release/bundle')
  mkdirSync(destination, {recursive:true})
  run('/usr/bin/ditto', [join(bundle,'macos/SOPs.app'), app])
  const archs = output('/usr/bin/lipo', ['-archs', join(app,'Contents/MacOS/SOPs')]).split(/\s+/)
  if (!archs.includes('arm64') || !archs.includes('x86_64')) throw Error('The Mac app needs both Intel and Apple silicon executables.')
  run(codesign, ['--verify', '--strict', '--deep', app])
  if (!signer) {
    run('/usr/bin/ditto', [join(bundle, 'dmg/SOPs_' + version + '_universal.dmg'), dmg])
    return
  }
  const stage = mkdtempSync(join(destination, 'notarize-'))
  try {
    const zip = join(stage, 'SOPs.zip')
    run('/usr/bin/ditto', ['-c', '-k', '--keepParent', app, zip])
    notarize(zip, signer.profile)
    staple(app)
    const volume = join(stage, 'volume')
    mkdirSync(volume)
    run('/usr/bin/ditto', [app, join(volume,'SOPs.app')])
    symlinkSync('/Applications', join(volume, 'Applications'))
    run('/usr/bin/hdiutil', ['create', '-format', 'UDZO', '-volname', 'SOPs', '-srcfolder', volume, dmg])
    run(codesign, ['--sign', signer.name, '--timestamp', dmg])
    notarize(dmg, signer.profile)
    staple(dmg)
    verifyApple(app, dmg)
  } finally {
    rmSync(stage, {recursive:true, force:true})
  }
}

function main([task, arg, option]) {
  if (process.platform !== 'darwin') throw Error('Run Apple signing on the team’s Mac.')
  if (task === 'check') return check()
  if (task === 'setup') {
    const account = arg?.trim()
    if (!account || !/^[^@\s-][^@\s]*@[^@\s]+\.[^@\s]+$/.test(account)) {
      throw Error('Enter the sign-in email for an Apple Account with access to the Overseed AI Inc. developer team.')
    }
    if (option) importCertificate(resolve(option))
    const selected = identity()
    run(xcrun, ['notarytool', 'store-credentials', selected.profile, '--apple-id', account, '--team-id', selected.team, '--validate'])
    return check()
  }
  if (task === 'build' && arg && (!option || option === '--local')) return build(arg, option === '--local')
  throw Error('Use pnpm signing:check, pnpm signing:setup <Apple Account email> [certificate.cer] or pnpm release:mac <folder> [--local].')
}

if (import.meta.main) {
  try { main(process.argv.slice(2)) }
  catch (error) { console.error(error.message); process.exitCode = 1 }
}
