<?php
// Writes down as JSON what Nextcloud knows about its files: people, groups, team folders, shares,
// links, favourites and tags. It only reads. `raff migrate script` prints this file, and docs/move.md
// says how to run it. The JSON has the scrambled passwords of public links in it, so delete it afterwards.

function stop(string $why): never
{
    file_put_contents('php://stderr', "$why\n");
    exit(1);
}

is_file('lib/base.php') || stop('Run this in the folder of Nextcloud, where occ is.');
define('OC_CONSOLE', 1); // like occ. Otherwise Nextcloud checks itself, and writes down what it finds
require_once getcwd() . '/lib/base.php';
ini_set('display_errors', 'stderr'); // only JSON on the way out
ini_set('memory_limit', '-1');

use OCP\App\IAppManager;
use OCP\Encryption\IManager;
use OCP\IConfig;
use OCP\IDBConnection;
use OCP\IGroupManager;
use OCP\IUserManager;
use OCP\Server;
use OCP\Share\IManager as ISharing;

$config = Server::get(IConfig::class);
if ($config->getSystemValue('maintenance', false)) {
    stop('Nextcloud is in maintenance mode, so it does not know everybody. Switch that off first: occ maintenance:mode --off');
}
// People from LDAP and the like.
method_exists(IAppManager::class, 'loadApps')
    ? Server::get(IAppManager::class)->loadApps()
    : OC_App::loadApps();

$db = Server::get(IDBConnection::class);
if ($config->getSystemValue('objectstore', null) || $config->getSystemValue('objectstore_multibucket', null)) {
    stop('This Nextcloud keeps its files in an object storage, so they are no files on a disk. Move them with rclone instead.');
}
if (Server::get(IManager::class)->isEnabled()) {
    stop('This Nextcloud encrypts its files. Decrypt them first: occ encryption:decrypt-all');
}
$data = rtrim((string) $config->getSystemValue('datadirectory', getcwd() . '/data'), '/');

$rows = fn (string $sql): array => $db->executeQuery($sql)->fetchAll();
$rows_if = fn (string $table): array =>
    $db->tableExists($table) ? $rows("select * from *PREFIX*$table") : [];

/** A place on the disk, without the data folder. Nothing if it is somewhere else. */
$inside = fn (string $path): ?string =>
    str_starts_with("$path/", "$data/") ? ltrim(substr($path, strlen($data)), '/') : null;

$people = [];
$paths = []; // where each storage is on the disk
$name = fn (string $storage): string => strlen($storage) > 64 ? md5($storage) : $storage;
Server::get(IUserManager::class)->callForAllUsers(function ($user) use (&$people, &$paths, $name, $inside) {
    $id = $user->getUID();
    $home = rtrim($user->getHome(), '/');
    $paths[$name("home::$id")] = $home;
    $has_files = is_dir("$home/files");
    $people[] = [
        'id' => $id,
        'name' => $user->getDisplayName(),
        'email' => $user->getEMailAddress() ?: null,
        'is_off' => !$user->isEnabled(),
        'is_guest' => $user->getBackendClassName() === 'Guests',
        'home' => $has_files ? $inside($home) : null,
        'is_elsewhere' => $has_files && $inside($home) === null,
    ];
});

$groups = [];
foreach (Server::get(IGroupManager::class)->search('') as $group) {
    $members = array_map(fn ($user) => $user->getUID(), array_values($group->getUsers()));
    $groups[] = ['id' => $group->getGID(), 'name' => $group->getDisplayName(), 'people' => $members];
}

$team_folders = $rows_if('group_folders');
$paths[$name("local::$data/")] = $data;
foreach ($team_folders as $row) {
    $folder = "$data/__groupfolders/{$row['folder_id']}";
    $paths[$name("local::$folder/")] = $folder;
}
$storages = [];
$strangers = []; // there are files of somebody, but nobody knows who that is
foreach ($rows('select numeric_id, id from *PREFIX*storages') as ['numeric_id' => $number, 'id' => $id]) {
    if (isset($paths[$id])) {
        $storages[$number] = $paths[$id];
    } elseif (str_starts_with($id, 'home::') && is_dir($data . '/' . substr($id, 6) . '/files')) {
        $strangers[] = substr($id, 6);
    }
}

// Encryption can be off now, and the files of before still encrypted.
$found = $db->executeQuery('select storage, path from *PREFIX*filecache where encrypted > 0');
while ($row = $found->fetch()) {
    $file = ($storages[$row['storage']] ?? '') . '/' . $row['path'];
    $is_in_use = preg_match('#^(files|__groupfolders/\d+)/#', $row['path']) && is_file($file);
    if ($is_in_use && file_get_contents($file, false, null, 0, 7) === 'HBEGIN:') {
        stop("Some files are still encrypted, such as $file. Decrypt them first: occ encryption:decrypt-all");
    }
}

$shares = $rows('select * from *PREFIX*share where share_type <> 2 order by id');
$stars = $rows("select c.uid, o.objid from *PREFIX*vcategory c join *PREFIX*vcategory_to_object o
    on o.categoryid = c.id where c.type = 'files' and c.category = '_\$!<Favorite>!\$_'");
$tags = $rows("select t.name, m.objectid from *PREFIX*systemtag t join *PREFIX*systemtag_object_mapping m
    on m.systemtagid = t.id where m.objecttype = 'files' and t.visibility = 1");
$rules = $rows_if('group_folders_acl');

// Older versions of the files of a team folder are in a folder with the number of the file.
$versions = [];
$drives = [];
foreach ($team_folders as $row) {
    $id = (int) $row['folder_id'];
    $folder = "$data/__groupfolders/$id";
    $is_new = in_array($folder, $storages, true); // in newer versions everything of it is together
    foreach (glob(($is_new ? "$folder/versions" : "$data/__groupfolders/versions/$id") . '/*/*') as $file) {
        if (ctype_digit(basename($file))) {
            $of = (int) basename(dirname($file));
            $versions[] = ['of' => $of, 'file' => $inside($file), 'changed_at' => (int) basename($file)];
        }
    }
    $drives[$id] = [
        'name' => trim($row['mount_point'], '/'),
        'folder' => $inside($is_new ? "$folder/files" : $folder),
        'members' => [],
    ];
}
foreach ($rows_if('group_folders_groups') as $row) {
    if (isset($drives[$row['folder_id']])) {
        $group = $row['group_id'] ?? '';
        $drives[$row['folder_id']]['members'][] = [
            'type' => $group === '' ? 'team' : 'group',
            'id' => $group === '' ? ($row['circle_id'] ?? '') : $group,
            'permissions' => (int) $row['permissions'],
            'manages' => false,
        ];
    }
}
foreach ($rows_if('group_folders_manage') as $row) {
    if (isset($drives[$row['folder_id']])) {
        $drives[$row['folder_id']]['members'][] = [
            'type' => $row['mapping_type'],
            'id' => $row['mapping_id'],
            'permissions' => 31,
            'manages' => true,
        ];
    }
}

// The place on the disk of everything above that has only a number.
$numbers = array_unique(array_map('intval', array_merge(
    array_column($shares, 'file_source'),
    array_column($stars, 'objid'),
    array_column($tags, 'objectid'),
    array_column($rules, 'fileid'),
    array_column($versions, 'of'),
)));
$places = [];
$unknown = []; // in a storage that is not on this disk
foreach (array_chunk($numbers, 500) as $some) {
    $some = implode(',', $some);
    foreach ($rows("select fileid, storage, path from *PREFIX*filecache where fileid in ($some)") as $row) {
        if (isset($storages[$row['storage']])) {
            $places[$row['fileid']] = $inside(rtrim($storages[$row['storage']] . '/' . $row['path'], '/'));
        } else {
            $unknown[$row['fileid']] = true;
        }
    }
}
$at = fn ($number): ?string => $places[(int) $number] ?? null;

// Here somebody may do less than in the folder above.
$rules = array_filter($rules, fn ($rule) => $rule['mask'] & ~$rule['permissions']);
$closed = array_map(fn ($rule) => $at($rule['fileid']), array_values($rules));
$is_unclear = (bool) array_filter($rules, fn ($rule) => isset($unknown[$rule['fileid']]));
foreach ($team_folders as $row) {
    // Where it is unclear what is closed, or everything is until somebody opens it, all of it is closed.
    if ($is_unclear || (($row['acl'] ?? 0) && ($row['acl_default_no_permission'] ?? 0))) {
        $closed[] = $drives[$row['folder_id']]['folder'];
    }
}

// Folders that only the apps of Nextcloud can open.
$locked = [];
foreach ($rows("select f.storage, f.path from *PREFIX*filecache f join *PREFIX*mimetypes m
    on m.id = f.mimetype where f.encrypted > 0 and m.mimetype = 'httpd/unix-directory'") as $row) {
    if (isset($storages[$row['storage']])) {
        $locked[] = $inside($storages[$row['storage']] . '/' . $row['path']);
    }
}

$no_download = function (array $share): bool {
    foreach (json_decode($share['attributes'] ?? '', true) ?: [] as $rule) {
        if (($rule['key'] ?? '') === 'download' && !($rule['value'] ?? $rule['enabled'] ?? true)) {
            return true;
        }
    }
    return (bool) ($share['hide_download'] ?? false);
};
// Nextcloud keeps shares and links that do not open any more.
$sharing = Server::get(ISharing::class);
$is_dead = function (array $share) use ($config, $sharing): bool {
    $owner = Server::get(IUserManager::class)->get($share['uid_owner']);
    $by = Server::get(IUserManager::class)->get($share['uid_initiator'] ?: $share['uid_owner']);
    $until = $share['password_expiration_time'] ?? null;
    return $config->getAppValue('core', 'shareapi_enabled', 'yes') !== 'yes'
        || !$owner?->isEnabled() || !$by?->isEnabled()
        || ($until && new DateTime($until) < new DateTime())
        || (in_array((int) $share['share_type'], [3, 4], true) && !$sharing->shareApiAllowLinks($owner));
};
$known = [
    'people' => $people,
    'groups' => $groups,
    'drives' => array_values($drives),
    'shares' => array_map(fn ($share) => [
        'type' => (int) $share['share_type'],
        'with' => $share['share_with'],
        'at' => $at($share['file_source']),
        'name' => (string) $share['file_target'],
        'owner' => $share['uid_owner'],
        'by' => $share['uid_initiator'] ?: $share['uid_owner'],
        'is_dead' => $is_dead($share),
        'permissions' => (int) $share['permissions'],
        'until' => $share['expiration'] ? (new DateTime($share['expiration']))->getTimestamp() : null,
        'no_download' => $no_download($share),
        'token' => $share['token'],
        'password' => $share['password'],
    ], $shares),
    'stars' => array_map(fn ($star) => ['person' => $star['uid'], 'at' => $at($star['objid'])], $stars),
    'tags' => array_map(fn ($tag) => ['name' => $tag['name'], 'at' => $at($tag['objectid'])], $tags),
    'rules' => $closed,
    'locked' => $locked,
    'strangers' => $strangers,
    'external' => array_column($rows_if('external_mounts'), 'mount_point'),
    'are_links_off' => $config->getAppValue('core', 'shareapi_allow_links', 'yes') !== 'yes',
    'versions' => array_map(fn ($version) => [...$version, 'of' => $at($version['of'])], $versions),
];
echo json_encode($known, JSON_THROW_ON_ERROR | JSON_INVALID_UTF8_SUBSTITUTE | JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE), "\n";
