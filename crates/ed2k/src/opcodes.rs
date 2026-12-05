//! The opcodes and tag names DDM sends or reads, from the public descriptions of the eDonkey2000
//! protocol and eMule's extensions to it.

// Client to server, and server to client (protocol 0xE3).
pub(crate) const OP_LOGINREQUEST: u8 = 0x01;
pub(crate) const OP_REJECT: u8 = 0x05;
pub(crate) const OP_OFFERFILES: u8 = 0x15;
pub(crate) const OP_GETSOURCES: u8 = 0x19;
pub(crate) const OP_CALLBACKREQUEST: u8 = 0x1C;
pub(crate) const OP_SERVERLIST: u8 = 0x32;
pub(crate) const OP_SERVERSTATUS: u8 = 0x34;
pub(crate) const OP_CALLBACKREQUESTED: u8 = 0x35;
pub(crate) const OP_CALLBACK_FAIL: u8 = 0x36;
pub(crate) const OP_SERVERMESSAGE: u8 = 0x38;
pub(crate) const OP_IDCHANGE: u8 = 0x40;
pub(crate) const OP_SERVERIDENT: u8 = 0x41;
pub(crate) const OP_FOUNDSOURCES: u8 = 0x42;
pub(crate) const OP_FOUNDSOURCES_OBFU: u8 = 0x44;

// Client to client (protocol 0xE3).
pub(crate) const OP_HELLO: u8 = 0x01;
pub(crate) const OP_SENDINGPART: u8 = 0x46;
pub(crate) const OP_REQUESTPARTS: u8 = 0x47;
pub(crate) const OP_FILEREQANSNOFIL: u8 = 0x48;
pub(crate) const OP_END_OF_DOWNLOAD: u8 = 0x49;
pub(crate) const OP_HELLOANSWER: u8 = 0x4C;
pub(crate) const OP_SETREQFILEID: u8 = 0x4F;
pub(crate) const OP_FILESTATUS: u8 = 0x50;
pub(crate) const OP_HASHSETREQUEST: u8 = 0x51;
pub(crate) const OP_HASHSETANSWER: u8 = 0x52;
pub(crate) const OP_STARTUPLOADREQ: u8 = 0x54;
pub(crate) const OP_ACCEPTUPLOADREQ: u8 = 0x55;
pub(crate) const OP_CANCELTRANSFER: u8 = 0x56;
pub(crate) const OP_OUTOFPARTREQS: u8 = 0x57;
pub(crate) const OP_REQUESTFILENAME: u8 = 0x58;
pub(crate) const OP_REQFILENAMEANSWER: u8 = 0x59;
pub(crate) const OP_QUEUERANK: u8 = 0x5C;

// eMule's extensions (protocol 0xC5).
pub(crate) const OP_EMULEINFO: u8 = 0x01;
pub(crate) const OP_EMULEINFOANSWER: u8 = 0x02;
pub(crate) const OP_COMPRESSEDPART: u8 = 0x40;
pub(crate) const OP_QUEUERANKING: u8 = 0x60;
pub(crate) const OP_COMPRESSEDPART_I64: u8 = 0xA1;
pub(crate) const OP_SENDINGPART_I64: u8 = 0xA2;
pub(crate) const OP_REQUESTPARTS_I64: u8 = 0xA3;

// Tag names (one byte).
pub(crate) const CT_NAME: u8 = 0x01;
pub(crate) const CT_PORT: u8 = 0x0F;
pub(crate) const CT_VERSION: u8 = 0x11;
pub(crate) const CT_SERVER_FLAGS: u8 = 0x20;
pub(crate) const CT_EMULE_MISCOPTIONS1: u8 = 0xFA;
pub(crate) const CT_EMULE_MISCOPTIONS2: u8 = 0xFE;
pub(crate) const FT_FILENAME: u8 = 0x01;
pub(crate) const FT_FILESIZE: u8 = 0x02;
pub(crate) const FT_FILESIZE_HI: u8 = 0x3A;
pub(crate) const ST_SERVERNAME: u8 = 0x01;
pub(crate) const ST_DESCRIPTION: u8 = 0x0B;

/// The eDonkey protocol version clients and servers say they speak.
pub(crate) const EDONKEY_VERSION: u32 = 0x3C;

// What DDM can do, as told to a server at login (CT_SERVER_FLAGS).
pub(crate) const SRVCAP_ZLIB: u32 = 0x0001;
pub(crate) const SRVCAP_NEWTAGS: u32 = 0x0008;
pub(crate) const SRVCAP_UNICODE: u32 = 0x0010;
pub(crate) const SRVCAP_LARGEFILES: u32 = 0x0100;

// What a server can do (OP_IDCHANGE's second number).
pub(crate) const SRV_TCPFLG_LARGEFILES: u32 = 0x0100;

/// A client ID under this is a "low ID": the server couldn't reach the client, which then can't
/// take connections; any other is the client's IPv4 address.
pub(crate) const LOW_ID_LIMIT: u32 = 0x0100_0000;

/// What DDM can do, as told to other clients (CT_EMULE_MISCOPTIONS1): Unicode names (bit 28),
/// compressed blocks (version 1, bits 20-23), and its shared files not listed (bit 2: only the
/// file being downloaded is shared).
pub(crate) const MISC1: u32 = (1 << 28) | (1 << 20) | (1 << 2);
/// CT_EMULE_MISCOPTIONS2: files over 4 GB (bit 4).
pub(crate) const MISC2: u32 = 1 << 4;
