// Made by ios/made.ts. Change nothing here.

import Foundation

/// One of the folders above.
nonisolated struct Above: Codable, Hashable, Sendable {
    var id: String
    /// Empty for the top folder of a drive.
    var name: String
}

nonisolated struct Accept: Codable, Hashable, Sendable {
    /// What comes after the `#` in the link.
    var key: String
    var password: String
}

/// One person or one group that may open something. If it is neither, it is a public link: then
/// everybody who has it can, and the name is that of what it opens.
nonisolated struct Access: Codable, Hashable, Sendable {
    var group: String?
    var id: String
    /// It was given here, and not on a folder above. Only here it can be changed.
    var isHere: Bool
    var level: Level
    var name: String
    var person: String?
}

/// A filter that is on.
nonisolated struct Active: Codable, Hashable, Sendable {
    var filter: Filter
    var label: String
    var value: String
    /// So much would be found without it.
    var without: Int
}

nonisolated struct Activity: Codable, Hashable, Sendable {
    /// The newest first.
    var done: [Done]
    /// If there is more after these: ask for it with this as `after`.
    var next: String?
}

nonisolated struct Added: Codable, Hashable, Sendable {
    var id: String
}

nonisolated struct Address: Codable, Hashable, Sendable {
    var address: String
    /// What public links begin with, if an environment variable gives them an address of their own.
    var links: String?
}

/// Error body returned by every route: `{ "message": "..." }` with a matching status code.
nonisolated struct ApiError: Codable, Hashable, Sendable {
    /// Human-readable explanation, safe to show to users.
    var message: String
}

nonisolated struct Back: Codable, Hashable, Sendable {
    /// Where it is now: the folder it was in, or the top folder if that one is gone.
    var folder: String
    /// The name can have a number now, if somebody else took it.
    var name: String
}

nonisolated struct Broken: Codable, Hashable, Sendable {
    /// Its address, without what comes after a `?` or `#`.
    var page: String
    /// What the browser says.
    var why: String
}

/// Only for the description of the API.
nonisolated struct SmallFiles: Codable, Hashable, Sendable {
    /// Then the files themselves, in the same order. This name is not looked at.
    var file: [String]
    /// First the list of all files, as JSON.
    var files: [NewFile]
}

/// What an admin changes about somebody. What is missing stays as it is, even if another admin
/// changed it a moment ago.
nonisolated struct Change: Codable, Hashable, Sendable {
    var email: String?
    var isAdmin: Bool?
    var isOff: Bool?
    var name: String?
}

nonisolated struct ChangeDrive: Codable, Hashable, Sendable {
    /// Nothing: the limit for all drives counts.
    var limitBytes: Int?
    /// Only for a shared drive.
    var name: String?
}

/// A file or folder that changed.
nonisolated struct ChangedItem: Codable, Hashable, Sendable {
    var drive: String
    /// The folder it is in now. Nothing if this person may not open that folder, if it is the top
    /// folder of a drive, or if it is gone.
    var folder: String?
    /// The folder it left, if this person may open that one.
    var from: String?
    var item: String
    /// Saved, moved, trashed, restored or shared. A newer Raff may know more.
    var kind: String
}

nonisolated struct ChangedSearch: Codable, Hashable, Sendable {
    var filters: String?
    var name: String?
}

nonisolated struct Changes: Codable, Hashable, Sendable {
    /// The oldest first. The same file can be in it more than once.
    var changes: [ChangedItem]
    /// There are more right now.
    var hasMore: Bool
    /// How all of them are now, except those that are gone or that I may not open any more.
    var items: [Found]
    /// Ask with this the next time.
    var next: String
    /// This device has to load everything again, and forget what it knows. It was away for too long,
    /// something closed for this person, or the server was restored from a backup.
    var startAgain: Bool
    /// So many news I have not seen yet, up to a hundred.
    var unseen: Int
}

nonisolated struct Choice: Codable, Hashable, Sendable {
    /// So much is left after choosing it.
    var count: Int
    var label: String
    /// What to write into the address.
    var value: String
}

nonisolated struct Code: Codable, Hashable, Sendable {
    var code: String
}

nonisolated struct ComeIn: Codable, Hashable, Sendable {
    var code: String
    var secret: String
}

/// Everything else in the list is not there.
nonisolated struct Compared: Codable, Hashable, Sendable {
    /// These are there already, counted from 0: as many bytes, and changed at the same moment.
    var same: [Int]
    /// Something else has the name of these.
    var taken: [Int]
}

nonisolated struct Confirm: Codable, Hashable, Sendable {
    var password: String
}

nonisolated struct Copied: Codable, Hashable, Sendable {
    var id: String
    /// The name can have a number now, if it was taken.
    var name: String
}

nonisolated struct CopyInto: Codable, Hashable, Sendable {
    var folder: String
}

/// Parts of the width and the height, all from 0 to 1.
nonisolated struct Crop: Codable, Hashable, Sendable {
    var height: Double
    var left: Double
    var top: Double
    var width: Double
}

/// A line in the list of devices, as the website and the app get it.
nonisolated struct Device: Codable, Hashable, Sendable {
    var createdAt: String
    /// The device that asks for this list.
    var current: Bool
    var id: String
    /// One of [`Kind`], or something that only a newer Raff knows.
    var kind: String
    var lastIp: String
    var lastUsedAt: String
    var method: String
    var name: String
}

nonisolated struct DeviceKey: Codable, Hashable, Sendable {
    /// The app sends it with everything: `Authorization: Bearer …`.
    var key: String
}

/// Everything out of [`crate::actions::What`] that has to do with a file or folder.
nonisolated enum Did: String, Known {
    case folderAdded
    case fileAdded
    case fileSaved
    case moved
    case copied
    case renamed
    case trashed
    case restored
    case versionRestored
    case deleted
    case trashEmptied
    case virusFound
    case accessGiven
    case accessTaken
    case linkMade
    case linkChanged
    case linkRemoved
    case linkOpened
    case unknown
}

/// One person did the same thing, once or many times.
nonisolated struct Done: Codable, Hashable, Sendable {
    /// The last time.
    var at: String
    /// With how many files and folders, and the first few of them.
    var count: Int
    var did: Did
    var firstAt: String
    /// From where to where it went. Only folders that I may open.
    var from: Above?
    var items: [Touched]
    var level: Level?
    var newName: String?
    /// The old and the new name.
    var oldName: String?
    /// Nothing for a visitor with a link, or if Raff did it by itself.
    var person: String?
    /// How often.
    var times: Int
    var to: Above?
    /// For whom it was opened or closed, and how far.
    var whom: String?
}

nonisolated struct Drive: Codable, Hashable, Sendable {
    /// Its top folder.
    var folder: String
    var id: String
    var isMine: Bool
    var level: Level
    /// Nothing means no limit.
    var limitBytes: Int?
    /// Empty for a personal drive.
    var name: String
    var usedBytes: Int
}

/// A line in the list of drives, for admins.
nonisolated struct DriveDetails: Codable, Hashable, Sendable {
    /// Its top folder.
    var folder: String
    /// The legal hold on all of it.
    var hold: String?
    var id: String
    var isShared: Bool
    /// Its own limit. Nothing if the one for all drives counts.
    var limitBytes: Int?
    /// Of a shared drive, or the name of whose drive it is.
    var name: String
    var usedBytes: Int
}

/// All of it happens in this order.
nonisolated struct Edit: Codable, Hashable, Sendable {
    /// What stays of it, as it stands then.
    var crop: Crop?
    /// Left and right change places.
    var isMirrored: Bool
    /// So many quarters to the right.
    var turns: Int
    /// The version that somebody was looking at.
    var version: String
    /// So many pixels wide in the end. It never gets bigger than it was.
    var width: Int?
}

nonisolated struct Edited: Codable, Hashable, Sendable {
    /// The same file, or the new one beside it.
    var id: String
}

/// A file that could not be read.
nonisolated struct Failed: Codable, Hashable, Sendable {
    var bytes: Int
    /// The name of its shared drive, or of the person whose drive it is in.
    var drive: String
    var id: String
    var name: String
    /// The same file can be there many times, also with other names. This is one of them.
    var places: Int
    var why: String
}

/// What a file is, whatever its name says.
nonisolated enum FileKind: String, Known {
    case pdf
    case doc
    case sheet
    case picture
    case video
    case sound
    case text
    case zip
    case unknown
}

/// One of them, with the name that it has in the address.
nonisolated enum Filter: String, Known {
    case `in`
    case type
    case date
    case opened
    case by
    case from
    case tag
    case size
    case starred
    case like
    case unknown
}

nonisolated struct Folder: Codable, Hashable, Sendable {
    var items: [Item]
    var level: Level
    /// If there is more after these: ask for it with this as `after`.
    var next: String?
    /// The way here from the highest folder that I may open. The last one is this folder.
    var way: [Above]
    /// Everything that changes from now on comes after this place, see `/api/changes`.
    var changes: String
    var drive: String
    /// The folder itself, like a list shows it. The top folder of a drive is in none.
    var itself: Found?
}

/// A file or folder outside of its folder.
nonisolated struct Found: Codable, Hashable, Sendable {
    var bytes: Int
    /// Of a file: when it was changed on the device it comes from.
    var changedAt: String
    /// The name of who changed it last.
    var changedBy: String?
    /// What it really is, if somebody looked inside already. Otherwise its name has to do.
    var fileKind: FileKind?
    /// There is one for the whole screen, because the file itself is big or no browser shows it.
    var hasLarge: Bool
    /// It has a public link.
    var hasLink: Bool
    /// There is a picture of what is in it, for a list.
    var hasSmall: Bool
    var id: String
    var isFolder: Bool
    /// By the person who asks.
    var isStarred: Bool
    var name: String
    /// What the virus scanner said. Nothing if it has not seen it.
    var scan: Scan?
    /// So many people and groups can open it because of a line right here, and not above.
    var sharedWith: Int
    /// The tags of the person who asks, by name.
    var tags: [String]
    /// Of a file: the newest one.
    var version: String?
    var drive: String
    /// The folder it is in. Nothing if this person may not open that one.
    var folder: Above?
    var level: Level
    /// The public link that I made for it.
    var link: MyLink?
    /// When I opened it last.
    var openedAt: String?
    /// The name of who shared exactly this with me.
    var sharedBy: String?
}

nonisolated struct FoundInside: Codable, Hashable, Sendable {
    var bytes: Int
    /// Of a file: when it was changed on the device it comes from.
    var changedAt: String
    /// The name of who changed it last.
    var changedBy: String?
    /// What it really is, if somebody looked inside already. Otherwise its name has to do.
    var fileKind: FileKind?
    /// There is one for the whole screen, because the file itself is big or no browser shows it.
    var hasLarge: Bool
    /// It has a public link.
    var hasLink: Bool
    /// There is a picture of what is in it, for a list.
    var hasSmall: Bool
    var id: String
    var isFolder: Bool
    /// By the person who asks.
    var isStarred: Bool
    var name: String
    /// What the virus scanner said. Nothing if it has not seen it.
    var scan: Scan?
    /// So many people and groups can open it because of a line right here, and not above.
    var sharedWith: Int
    /// The tags of the person who asks, by name.
    var tags: [String]
    /// Of a file: the newest one.
    var version: String?
    var drive: String
    /// The folder it is in. Nothing if this person may not open that one.
    var folder: Above?
    var level: Level
    /// The public link that I made for it.
    var link: MyLink?
    /// When I opened it last.
    var openedAt: String?
    /// The name of who shared exactly this with me.
    var sharedBy: String?
    /// The first page with the words, if it has more than one.
    var page: Int?
    /// What is written around the words. Every second piece is one of them.
    var text: [String]
}

nonisolated struct Give: Codable, Hashable, Sendable {
    var group: String?
    /// View, edit or manage.
    var level: Level
    /// Either a person or a group.
    var person: String?
}

nonisolated struct PeopleGroup: Codable, Hashable, Sendable {
    var id: String
    var name: String
    /// How many people are in it.
    var people: Int
}

nonisolated struct GroupName: Codable, Hashable, Sendable {
    var name: String
}

nonisolated struct HalfWay: Codable, Hashable, Sendable {
    /// Not logged in yet: an authenticator code has to follow.
    var needsCode: Bool
}

/// What happens if a file with this name is there already.
nonisolated enum IfExists: String, Known {
    case newVersion
    case keepBoth
    case skip
    case unknown
}

nonisolated struct Inside: Codable, Hashable, Sendable {
    var files: [FoundInside]
    /// These are only the best ones. Others have the words too.
    var hasMore: Bool
    /// So many files in the same drives are not read yet, and can be missing here.
    var unread: Int
}

nonisolated struct Invited: Codable, Hashable, Sendable {
    var email: String
    var name: String
}

/// A line in a list of files, as the website and the app get it.
nonisolated struct Item: Codable, Hashable, Sendable {
    var bytes: Int
    /// Of a file: when it was changed on the device it comes from.
    var changedAt: String
    /// The name of who changed it last.
    var changedBy: String?
    /// What it really is, if somebody looked inside already. Otherwise its name has to do.
    var fileKind: FileKind?
    /// There is one for the whole screen, because the file itself is big or no browser shows it.
    var hasLarge: Bool
    /// It has a public link.
    var hasLink: Bool
    /// There is a picture of what is in it, for a list.
    var hasSmall: Bool
    var id: String
    var isFolder: Bool
    /// By the person who asks.
    var isStarred: Bool
    var name: String
    /// What the virus scanner said. Nothing if it has not seen it.
    var scan: Scan?
    /// So many people and groups can open it because of a line right here, and not above.
    var sharedWith: Int
    /// The tags of the person who asks, by name.
    var tags: [String]
    /// Of a file: the newest one.
    var version: String?
}

nonisolated struct Keep: Codable, Hashable, Sendable {
    var createdAt: String
    /// The name of who decided it.
    var createdBy: String?
    /// The name of the drive, or of whose drive it is.
    var drive: String
    var id: String
    /// The file or folder, with everything in it. The top folder means a whole drive.
    var item: String
    /// Empty for a whole drive.
    var name: String
    var reason: String
}

nonisolated struct KeepThis: Codable, Hashable, Sendable {
    /// A file or folder. For a whole drive: its top folder.
    var item: String
    /// Why, for whoever asks years later.
    var reason: String
}

nonisolated struct Key: Codable, Hashable, Sendable {
    /// What comes after the `#` in the link.
    var key: String
}

nonisolated struct Leave: Codable, Hashable, Sendable {
    /// They want another account, so the SSO has to ask, even if it still knows somebody.
    var another: Bool?
    /// For a new Raff: the code from the log of the server.
    var code: String?
    /// The key of the link that invited them.
    var invitation: String?
    /// The page they want to see afterwards.
    var to: String
    var why: Why
}

nonisolated struct Left: Codable, Hashable, Sendable {
    var url: String
}

nonisolated struct LetIn: Codable, Hashable, Sendable {
    /// What the phone is called, for the list of devices.
    var name: String
    /// The SHA-256 of the app's secret, as 43 letters (base64url).
    var secret: String
}

/// What somebody may do, from least to most.
nonisolated enum Level: String, Known {
    case view
    case edit
    case manage
    case owner
    case unknown
}

nonisolated struct InviteLink: Codable, Hashable, Sendable {
    /// They got it by mail too.
    var isMailed: Bool
    /// Works for a week, and only once.
    var link: String
    /// Why the mail was not sent. Nothing if there is no mail server.
    var trouble: String?
}

nonisolated struct LinkRules: Codable, Hashable, Sendable {
    /// Without it, the end stays as it is. With `null` it works until somebody removes it.
    var expiresAt: String?
    /// Without it, the password stays as it is. An empty one takes it away.
    var password: String?
}

/// A part of what is in a folder: folders first, both by name.
nonisolated struct FolderPart: Codable, Hashable, Sendable {
    var items: [Item]
    var level: Level
    /// If there is more after these: ask for it with this as `after`.
    var next: String?
    /// The way here from the highest folder that I may open. The last one is this folder.
    var way: [Above]
}

nonisolated struct LoginBody: Codable, Hashable, Sendable {
    var email: String
    var password: String
}

/// The variables that start with `RAFF__MAIL__`, and also what is in the database.
nonisolated struct MailServer: Codable, Hashable, Sendable {
    /// The address that people see as the sender.
    var from: String?
    var host: String?
    /// Never comes back out of Raff. Without one, the one from before stays.
    var password: String?
    /// Without one the usual one.
    var port: Int?
    var security: Security?
    /// Nothing if the server asks for no login.
    var user: String?
}

nonisolated struct MailSettings: Codable, Hashable, Sendable {
    /// It comes from environment variables. Only there can it be changed.
    var isFixed: Bool
    /// Without its password. Nothing if there is none.
    var server: MailServer?
    /// Why the last mail was not sent.
    var trouble: String?
}

nonisolated struct Mails: Codable, Hashable, Sendable {
    /// Without a mail server nobody gets any.
    var isPossible: Bool
    /// About these I get none.
    var quiet: [Topic]
}

nonisolated struct Me: Codable, Hashable, Sendable {
    var email: String
    /// The top folder of my own drive.
    var folder: String
    var id: String
    var isAdmin: Bool
    var name: String
}

nonisolated struct Member: Codable, Hashable, Sendable {
    var email: String
    var id: String
    var name: String
}

nonisolated struct FilterMenu: Codable, Hashable, Sendable {
    var choices: [Choice]
    var filter: Filter
}

nonisolated struct MyLink: Codable, Hashable, Sendable {
    var expiresAt: String?
    var hasPassword: Bool
    /// How often somebody opened it.
    var opened: Int
}

nonisolated struct MyPush: Codable, Hashable, Sendable {
    /// Where this device gets its messages. Nothing if it gets none.
    var endpoint: String?
    /// The key of this Raff. A device signs up with it, and then takes messages only from here.
    var key: String
}

nonisolated struct Narrow: Codable, Hashable, Sendable {
    var active: [Active]
    /// So much is found, by name or by what is inside.
    var count: Int
    /// There is so much that nobody counted to the end: every number is the least that there is.
    var isMore: Bool
    /// Only those with something to choose from.
    var menus: [FilterMenu]
}

nonisolated struct NewDrive: Codable, Hashable, Sendable {
    /// Its top folder.
    var folder: String
    var id: String
}

/// Bigger files come one by one, see uploads.rs.
nonisolated struct NewFile: Codable, Hashable, Sendable {
    /// When it was changed on the device it comes from.
    var changedAt: String?
    var ifExists: IfExists?
    /// Its name, with folders if it has any: `Trip/Day 1/boat.jpg`. Missing folders are made.
    var path: String
}

nonisolated struct NewFolder: Codable, Hashable, Sendable {
    var name: String
}

nonisolated struct NewGroup: Codable, Hashable, Sendable {
    var id: String
}

nonisolated struct NewKeep: Codable, Hashable, Sendable {
    var id: String
}

nonisolated struct NewLimit: Codable, Hashable, Sendable {
    /// Nothing means no limit.
    var limitBytes: Int?
}

nonisolated struct NewPassword: Codable, Hashable, Sendable {
    var new: String
    /// Not needed if there was none, for example because they only used SSO.
    var old: String?
}

nonisolated struct NewPerson: Codable, Hashable, Sendable {
    var email: String
    var isAdmin: Bool
    var name: String
}

/// Only what should change.
nonisolated struct NewPlace: Codable, Hashable, Sendable {
    var folder: String?
    var name: String?
}

nonisolated struct NewProgram: Codable, Hashable, Sendable {
    /// How its owner recognizes it in the list of devices.
    var name: String
}

/// What the push service of a browser or phone gave to this device.
nonisolated struct NewPush: Codable, Hashable, Sendable {
    var auth: String
    var endpoint: String
    /// Called `p256dh` in browsers.
    var key: String
}

nonisolated struct NewSearch: Codable, Hashable, Sendable {
    /// What is behind the `?` of a search, such as `text=boat&type=pdf`.
    var filters: String
    var name: String
}

nonisolated struct NewSecret: Codable, Hashable, Sendable {
    var secret: String
    /// The same as a link, for a QR code.
    var url: String
}

nonisolated struct NewTag: Codable, Hashable, Sendable {
    var id: String
}

nonisolated struct NewestVersion: Codable, Hashable, Sendable {
    /// The newest one of the app that asks. It can be older than that of the server.
    var app: String?
    /// The app that asks is older than that.
    var forApp: Bool
    /// The server is older than that.
    var forServer: Bool
    /// What is new in it.
    var link: String
    var version: String
}

nonisolated struct News: Codable, Hashable, Sendable {
    var at: String
    /// The name of who did it.
    var by: String?
    /// How many files are damaged.
    var count: Int?
    /// Where it is, if I may open that.
    var folder: String?
    var id: String
    /// Where the new device was.
    var ip: String?
    var isFolder: Bool
    var isSeen: Bool
    /// The file or folder. Nothing if I may not open it any more, or if it is not here.
    var item: String?
    var kind: NewsKind
    /// What it is called, or was called then. For a new device: the name of that.
    var name: String?
}

nonisolated enum NewsKind: String, Known {
    case shared
    case newDevice
    case virus
    case diskLow
    case diskFull
    case damaged
    case scannerGone
    case unknown
}

nonisolated struct NewsList: Codable, Hashable, Sendable {
    /// The newest first.
    var news: [News]
    /// If there is more after these: ask for it with this as `after`.
    var next: String?
}

nonisolated struct NotMade: Codable, Hashable, Sendable {
    /// Which of the asked ones it is, counted from 0.
    var at: Int
    var why: String
}

/// Often one filter. If several words could be one, the first offer is all of them together.
nonisolated struct Offer: Codable, Hashable, Sendable {
    /// So much is found then.
    var count: Int
    var filters: [Offered]
    var isMore: Bool
    /// What is left of the text when somebody takes it.
    var text: String
}

nonisolated struct Offered: Codable, Hashable, Sendable {
    var filter: Filter
    var label: String
    var value: String
}

nonisolated struct OnDevice: Codable, Hashable, Sendable {
    var bytes: Int
    /// When it was changed on the device.
    var changedAt: String?
    /// Where it should go, such as `Trip/Day 1/boat.jpg`.
    var path: String
}

nonisolated struct Only: Codable, Hashable, Sendable {
    var only: Bool
}

nonisolated struct OpenLink: Codable, Hashable, Sendable {
    /// What comes after the `#` in the link.
    var key: String
    var password: String?
}

nonisolated struct OpenedLink: Codable, Hashable, Sendable {
    /// The name of who made the link.
    var createdBy: String?
    /// For the other addresses.
    var id: String?
    /// What it opens.
    var item: Item?
    /// Ask again, with the password. Everything else is empty.
    var needsPassword: Bool
    /// A new file is checked for viruses. Until then it does not open.
    var scansFiles: Bool
}

/// What became of one file.
nonisolated struct Outcome: Codable, Hashable, Sendable {
    /// It is saved, and this is its ID. Nothing if there is a problem, or if it was skipped because
    /// another file has its name.
    var id: String?
    /// The name it has now.
    var name: String
    /// Why it is not saved.
    var problem: String?
}

/// What Raff itself needs beside the files, in bytes. It counts for nobody's limit.
nonisolated struct OwnStorage: Codable, Hashable, Sendable {
    var database: Int
    /// What the files are about.
    var meanings: Int
    /// Small pictures and other previews.
    var previews: Int
    /// All words of all files.
    var words: Int
}

/// A line in the list of passkeys, as the website gets it.
nonisolated struct Passkey: Codable, Hashable, Sendable {
    var createdAt: String
    var id: String
    var lastUsedAt: String?
    var name: String
}

/// A line in the list of people, for admins.
nonisolated struct Person: Codable, Hashable, Sendable {
    var email: String
    var id: String
    /// Their link waits to be used until then.
    var invitedUntil: String?
    var isAdmin: Bool
    /// Switched off: cannot log in, but their files and their name stay.
    var isOff: Bool
    var lastSeenAt: String?
    var name: String
}

/// What the camera wrote into a photo. Everything can be missing.
nonisolated struct PhotoAbout: Codable, Hashable, Sendable {
    /// The number after "f/".
    var aperture: Double?
    var camera: String?
    /// In seconds.
    var exposure: Double?
    /// In millimetres, as on an old camera with film.
    var focalLength: Int?
    var height: Int?
    var iso: Int?
    var lens: String?
    var place: PhotoPlace?
    /// What the clock of the camera showed, such as `2026-05-06T07:08:09`. Nobody knows its time zone.
    var takenAt: String?
    /// In pixels, as it is shown.
    var width: Int?
}

nonisolated struct PhotoPlace: Codable, Hashable, Sendable {
    var latitude: Double
    var longitude: Double
    /// The nearest one, if there is one at all.
    var town: PhotoTown?
}

nonisolated struct PhotoTown: Codable, Hashable, Sendable {
    /// The two letters of its country, such as "MY".
    var country: String
    var kilometres: Double
    var name: String
}

nonisolated struct Problem: Codable, Hashable, Sendable {
    /// Where it is in the zip.
    var path: String
    var why: String
}

nonisolated struct Program: Codable, Hashable, Sendable {
    /// Shown only now. Nobody can read it again.
    var password: String
}

nonisolated struct Progress: Codable, Hashable, Sendable {
    var bytesHere: Int
    var bytesTotal: Int
    /// The file it became. Only then it is saved. If all bytes are here and this is still empty, it
    /// was skipped, because another file has its name.
    var file: String?
}

nonisolated struct Prove: Codable, Hashable, Sendable {
    /// The same as for a login.
    var secret: String
}

nonisolated struct PublicLink: Codable, Hashable, Sendable {
    /// The link itself.
    var address: String
    /// The name of who made it, or changed it last.
    var createdBy: String
    var expiresAt: String?
    var hasPassword: Bool
    var lastOpenedAt: String?
    /// How often somebody opened it. The same browser counts once a day.
    var opened: Int
}

nonisolated struct Quiet: Codable, Hashable, Sendable {
    /// About these I want none.
    var quiet: [Topic]
}

nonisolated struct Recovery: Codable, Hashable, Sendable {
    /// Shown only this one time.
    var recoveryCodes: [String]
}

nonisolated struct SaveSso: Codable, Hashable, Sendable {
    var clientId: String
    /// Only needed for a new SSO, or to change it.
    var clientSecret: String?
    var isOn: Bool
    var issuer: String
    var name: String
    var newPeople: Bool
    /// The SSO gave us none, because PKCE is enough for it.
    var withoutSecret: Bool?
}

nonisolated struct SavedSearch: Codable, Hashable, Sendable {
    /// What to put behind the `?` of a search, such as `text=boat&type=pdf`.
    var filters: String
    var id: String
    var name: String
}

nonisolated enum Scan: String, Known {
    case clean
    case infected
    case not_scannable
    case unknown
}

nonisolated struct SearchSaved: Codable, Hashable, Sendable {
    var id: String
}

nonisolated enum Security: String, Known {
    case tls
    case starttls
    case none
    case unknown
}

nonisolated struct Seen: Codable, Hashable, Sendable {
    /// The newest one that I saw.
    var last: String
}

nonisolated struct Setup: Codable, Hashable, Sendable {
    /// From the log of the server.
    var code: String
    var email: String
    var name: String
    var password: String
}

nonisolated struct Several: Codable, Hashable, Sendable {
    /// Files and folders.
    var item: [String]
}

/// Several files and folders of one zip.
nonisolated struct SeveralInside: Codable, Hashable, Sendable {
    var item: [String]
}

nonisolated struct SharedDrive: Codable, Hashable, Sendable {
    /// Nothing: the limit for all drives counts.
    var limitBytes: Int?
    var name: String
}

/// A person or a group that something can be shared with.
nonisolated struct Somebody: Codable, Hashable, Sendable {
    /// Nothing for a group.
    var email: String?
    var id: String
    var isGroup: Bool
    var name: String
}

/// For the login page.
nonisolated struct SsoButton: Codable, Hashable, Sendable {
    var id: String
    var name: String
}

/// For admins.
nonisolated struct SsoDetails: Codable, Hashable, Sendable {
    var clientId: String
    /// An app can be newer than its Raff, and an older Raff does not say this.
    var hasSecret: Bool?
    var id: String
    var isOn: Bool
    /// Its address.
    var issuer: String
    var name: String
    /// Whoever can log in there may use Raff, without an invitation.
    var newPeople: Bool
    /// How many people use it.
    var people: Int
}

nonisolated struct SsoSettings: Codable, Hashable, Sendable {
    var all: [SsoDetails]
    /// This one comes from environment variables. Only there can it be changed.
    var fixed: String?
    /// Nobody gets in without an SSO: no password, code or passkey counts.
    var only: Bool
    /// An environment variable says so. Only there can it be changed.
    var onlyIsFixed: Bool
}

/// What the website needs to know first.
nonisolated struct Start: Codable, Hashable, Sendable {
    /// What this server can do, for apps. A newer one may need more.
    var api: Int
    /// If not, this Raff is new and wants its first person.
    var isSetUp: Bool
    var me: Me?
    /// They are the only ways: no password, code or passkey counts.
    var onlySso: Bool
    /// A new file is checked for viruses. Until then only who uploaded it can open it.
    var scansFiles: Bool
    /// The other ways to log in.
    var sso: [SsoButton]
}

nonisolated struct StorageParts: Codable, Hashable, Sendable {
    var fileBytes: Int
    /// The 100 biggest files.
    var files: [Found]
    /// The 100 biggest folders. Their size is that of everything in them. A folder that has nearly
    /// nothing but one big folder in it is left out.
    var folders: [Found]
    /// Only the trash needs these.
    var trashBytes: Int
    /// Everything together. The same file twice needs no more space.
    var usedBytes: Int
    /// Only older versions need these. They go away by themselves.
    var versionBytes: Int
}

nonisolated struct StorageSettings: Codable, Hashable, Sendable {
    var diskBytes: Int
    /// What still fits on the disk of the server.
    var diskFree: Int
    /// It comes from an environment variable. Only there can it be changed.
    var isFixed: Bool
    /// For every drive without a limit of its own. Nothing means no limit.
    var limitBytes: Int?
}

/// One sheet of a table, as text.
nonisolated struct Sheet: Codable, Hashable, Sendable {
    var columns: [TableColumn]
    /// The first line says what is in each column.
    var hasHead: Bool
    /// The file has more. These are the first 200,000 lines, or fewer if they are long or somebody
    /// wanted a short one.
    var isCut: Bool
    /// Every line ends with its last value, and the table with its last line that has one.
    var rows: [[String]]
    /// Which of them this is.
    var sheet: Int
    /// The names of all sheets. A file without sheets has none.
    var sheets: [String]
}

nonisolated struct TableColumn: Codable, Hashable, Sendable {
    /// Most of it are numbers.
    var isNumber: Bool
    /// The letters of its longest value.
    var width: Int
}

nonisolated struct Tag: Codable, Hashable, Sendable {
    var id: String
    var name: String
}

nonisolated struct TagName: Codable, Hashable, Sendable {
    var name: String
}

nonisolated struct ServerTask: Codable, Hashable, Sendable {
    /// So many it did, since nothing was left the last time.
    var done: Int
    /// So many files it could not read.
    var failed: Int
    /// So many files are waiting for it.
    var left: Int
    /// How much of the work is done, from 0 to 1. Long files are more work, so this is not `done` of all.
    var part: Double?
    var perMinute: Double?
    var secondsLeft: Double?
    /// Why nothing goes on right now.
    var trouble: String?
}

/// One that an admin can turn on and off.
nonisolated struct TaskWithSwitch: Codable, Hashable, Sendable {
    /// An environment variable says so. Only there can it be changed.
    var isFixed: Bool
    var isOn: Bool
    /// So much is left, also while it is off.
    var task: ServerTask
}

nonisolated struct Tasks: Codable, Hashable, Sendable {
    /// Learns what they are about, for finding them with other words. Nothing if it cannot do that.
    var learning: TaskWithSwitch?
    /// Reads all files for the search, and makes small pictures.
    var looking: ServerTask?
    /// Reads what is written in scans and photos. Nothing if it cannot do that.
    var reading: TaskWithSwitch?
    /// The virus scanner. Nothing if there is none.
    var scanning: ServerTask?
}

/// What somebody can switch off as mail.
nonisolated enum Topic: String, Known {
    case shares
    case logins
    case viruses
    case server
    case unknown
}

nonisolated struct Touched: Codable, Hashable, Sendable {
    var id: String
    var isFolder: Bool
    var isHere: Bool
    /// If it is not here any more, the name it had then.
    var name: String
}

nonisolated struct Trash: Codable, Hashable, Sendable {
    /// After so many days things in the trash are gone for ever.
    var days: Int
    var items: [TrashItem]
    /// If there is more after these: ask for it with this as `after`.
    var next: String?
}

/// A line in the list of the trash.
nonisolated struct TrashItem: Codable, Hashable, Sendable {
    var bytes: Int
    /// What it really is, as in every other list.
    var fileKind: FileKind?
    /// The name of the folder it was in. Empty for the top folder of a drive.
    var folder: String?
    var id: String
    var isFolder: Bool
    var name: String
    var trashedAt: String
    /// The name of who did it.
    var trashedBy: String?
}

nonisolated struct Tree: Codable, Hashable, Sendable {
    var failed: [NotMade]
    /// So many were not there before.
    var new: Int
}

nonisolated struct TurnOn: Codable, Hashable, Sendable {
    /// The first one from the app.
    var code: String
    var secret: String
}

nonisolated struct TurnTask: Codable, Hashable, Sendable {
    var isOn: Bool
}

nonisolated struct Typed: Codable, Hashable, Sendable {
    /// From the app, or a recovery code.
    var code: String
}

nonisolated struct Unpacked: Codable, Hashable, Sendable {
    /// So many are not.
    var failed: Int
    /// So many files are saved.
    var files: Int
    /// The new folder. Nothing if there was nothing good in the zip.
    var id: String?
    /// It has a number if there was a folder with its name.
    var name: String
    /// The first 100 of those.
    var problems: [Problem]
    /// Why it stopped before the end.
    var stopped: String?
}

nonisolated struct Version: Codable, Hashable, Sendable {
    var bytes: Int
    /// When it was uploaded.
    var createdAt: String
    /// The name of who uploaded it.
    var createdBy: String?
    var id: String
    var isNewest: Bool
}

nonisolated struct Versions: Codable, Hashable, Sendable {
    /// Nothing if this server cannot or must not ask for it.
    var newest: NewestVersion?
    /// The one of this server.
    var server: String
}

nonisolated struct Ways: Codable, Hashable, Sendable {
    /// They type an authenticator code after the password.
    var hasCodes: Bool
    var hasPassword: Bool
    var passkeys: [Passkey]
    var recoveryCodesLeft: Int
    /// The IDs of the connected SSOs.
    var sso: [String]
}

/// Why somebody goes to the SSO.
nonisolated enum Why: String, Known {
    case logIn
    case setUp
    case connect
    case confirm
    case unknown
}

nonisolated struct Written: Codable, Hashable, Sendable {
    var version: String
}

nonisolated struct ZipFolder: Codable, Hashable, Sendable {
    /// There are not more than these.
    var isWhole: Bool
    /// Folders first, both by name.
    var items: [ZipItem]
    /// I may add something to the folder it is in, so it can be unpacked there.
    var mayUnpack: Bool
    /// The folders above the zip, the highest first.
    var way: [Above]
    /// The zip itself, as a list shows it.
    var zip: Item
}

/// A file or folder in a zip.
nonisolated struct ZipItem: Codable, Hashable, Sendable {
    /// Of a folder: everything in it.
    var bytes: Int
    /// Not every zip knows it.
    var changedAt: String?
    /// For a folder it is the way to it, with a "/" at its end.
    var id: String
    var isFolder: Bool
    /// It needs a password, so it cannot be opened here.
    var isLocked: Bool
    var name: String
}

/// What is in a folder of a zip.
nonisolated struct ZipLines: Codable, Hashable, Sendable {
    /// There are not more than these.
    var isWhole: Bool
    /// Folders first, both by name.
    var items: [ZipItem]
}
