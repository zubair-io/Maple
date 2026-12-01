// The Windows half of LegacyCloudCleanup: cldapi and kernel32 probes for the
// retired Maple Cloud sync root, and the maple-app:// handler removal.
// Declarations follow cfapi.h on x64; only the calls the cleanup needs.

using System;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading.Tasks;
using Microsoft.Win32;
using Microsoft.Win32.SafeHandles;

namespace Maple.WinUI.Services.LegacyCloud
{
    internal static class LegacyCloudCleanupWindows
    {
        private const string ProtocolScheme = "maple-app";
        private const string ProviderName = "Maple";

        /// <summary>Settings are rewritten here, before the window exists; the
        /// file system and registry work moves off the launch path.</summary>
        internal static void Run()
        {
            var paths = LegacyCloudPaths.ForCurrentUser();
            LegacyCloudCleanup.RetireSettings(paths.SettingsFile);
            Task.Run(() =>
            {
                try { LegacyCloudCleanup.Run(paths, Platform); }
                catch (Exception ex) { DiagLog.Write($"[legacy-cloud] cleanup aborted: {ex.Message}"); }
            });
        }

        private static LegacyCloudPlatform Platform { get; } = new(
            IsMapleSyncRoot,
            EmptyListingProvider.Connect,
            new CleanupProbes(TryRemoveUnmodifiedPlaceholder, TryRemoveUnpopulatedPlaceholderDirectory),
            CfApi.CfUnregisterSyncRoot,
            RemoveProtocolHandler);

        private static void RemoveProtocolHandler()
        {
            using (var existing = Registry.CurrentUser.OpenSubKey($@"Software\Classes\{ProtocolScheme}"))
            {
                if (existing == null)
                    return;
            }
            var exePath = Process.GetCurrentProcess().MainModule?.FileName;
            if (!string.IsNullOrEmpty(exePath))
            {
                try
                {
                    Microsoft.Windows.AppLifecycle.ActivationRegistrationManager
                        .UnregisterForProtocolActivation(ProtocolScheme, exePath);
                }
                catch (Exception ex)
                {
                    DiagLog.Write($"[legacy-cloud] SDK protocol unregistration failed: {ex.Message}");
                }
            }
            Registry.CurrentUser.DeleteSubKeyTree($@"Software\Classes\{ProtocolScheme}", throwOnMissingSubKey: false);
            DiagLog.Write("[legacy-cloud] removed the maple-app protocol handler");
        }

        /// <summary>True only for a registered sync root whose provider name is
        /// Maple's: another provider's root at the same path is not ours.</summary>
        private static bool IsMapleSyncRoot(string path)
        {
            if (!Directory.Exists(path))
                return false;
            try
            {
                var info = new byte[CfApi.CF_SYNC_ROOT_PROVIDER_INFO_SIZE];
                var hr = CfApi.CfGetSyncRootInfoByPath(
                    path, CfApi.CF_SYNC_ROOT_INFO_PROVIDER, info, (uint)info.Length, out var returned);
                if (hr != 0 || returned < CfApi.CF_SYNC_ROOT_PROVIDER_INFO_NAME_OFFSET + 2)
                    return false;
                var name = Encoding.Unicode.GetString(
                    info, CfApi.CF_SYNC_ROOT_PROVIDER_INFO_NAME_OFFSET, CfApi.CF_SYNC_ROOT_PROVIDER_INFO_NAME_BYTES);
                return name.Split('\0')[0] == ProviderName;
            }
            catch (DllNotFoundException)
            {
                return false;
            }
        }

        /// <summary>A placeholder the platform still marks in-sync and unpinned:
        /// Maple created it and nothing has written to it since. Plain files
        /// carry no reparse tag and a written-to placeholder loses its in-sync
        /// bit; both are kept.</summary>
        private static RemovalOutcome TryRemoveUnmodifiedPlaceholder(string path) =>
            RemoveIfState(path, CfApi.CF_PLACEHOLDER_STATE_PLACEHOLDER | CfApi.CF_PLACEHOLDER_STATE_IN_SYNC);

        /// <summary>A directory placeholder Explorer never opened: still
        /// partial, so nothing local exists beneath it.</summary>
        private static RemovalOutcome TryRemoveUnpopulatedPlaceholderDirectory(string path) =>
            RemoveIfState(path, CfApi.CF_PLACEHOLDER_STATE_PLACEHOLDER
                | CfApi.CF_PLACEHOLDER_STATE_IN_SYNC
                | CfApi.CF_PLACEHOLDER_STATE_PARTIAL);

        /// <summary>Classifies and deletes through one handle, so whatever the
        /// path names after the probe is untouched. Deletion takes effect when
        /// the handle closes.</summary>
        private static RemovalOutcome RemoveIfState(string path, uint required)
        {
            using var handle = Win32.OpenReparsePoint(path);
            var (attributes, reparseTag) = Win32.ReadAttributeTag(handle, path);
            var state = CfApi.CfGetPlaceholderStateFromAttributeTag(attributes, reparseTag);
            if (state == CfApi.CF_PLACEHOLDER_STATE_INVALID || (state & required) != required)
                return RemovalOutcome.NotEligible;
            if (!IsUnpinnedInSync(handle))
                return RemovalOutcome.NotEligible;
            return Win32.MarkForDeletion(handle) ? RemovalOutcome.Removed : RemovalOutcome.Failed;
        }

        private static bool IsUnpinnedInSync(SafeFileHandle handle)
        {
            var size = Marshal.SizeOf<CfApi.CF_PLACEHOLDER_BASIC_INFO>() + 4096;
            var buffer = Marshal.AllocHGlobal(size);
            try
            {
                if (CfApi.CfGetPlaceholderInfo(handle, CfApi.CF_PLACEHOLDER_INFO_BASIC, buffer, (uint)size, out _) != 0)
                    return false;
                var info = Marshal.PtrToStructure<CfApi.CF_PLACEHOLDER_BASIC_INFO>(buffer);
                return info.InSyncState == CfApi.CF_IN_SYNC_STATE_IN_SYNC && info.PinState != CfApi.CF_PIN_STATE_PINNED;
            }
            finally { Marshal.FreeHGlobal(buffer); }
        }

        /// <summary>Stands in for the removed provider while the sweep runs.
        /// Every folder listing it is asked for completes with no new
        /// entries, so a folder Explorer never listed shows only what is
        /// already on disk and the sweep can enter it. It serves nothing
        /// else: the probes open reparse points, never file data.</summary>
        private sealed class EmptyListingProvider : IDisposable
        {
            private static readonly CfApi.CfCallback FetchPlaceholders = CompleteWithNoEntries;
            private readonly long _connectionKey;

            private EmptyListingProvider(long connectionKey) => _connectionKey = connectionKey;

            internal static IDisposable Connect(string root)
            {
                var table = new[]
                {
                    new CfApi.CF_CALLBACK_REGISTRATION
                    {
                        Type = CfApi.CF_CALLBACK_TYPE_FETCH_PLACEHOLDERS,
                        Callback = Marshal.GetFunctionPointerForDelegate(FetchPlaceholders),
                    },
                    new CfApi.CF_CALLBACK_REGISTRATION { Type = CfApi.CF_CALLBACK_TYPE_NONE },
                };
                var hr = CfApi.CfConnectSyncRoot(root, table, IntPtr.Zero, 0, out var connectionKey);
                if (hr == 0)
                    return new EmptyListingProvider(connectionKey);
                DiagLog.Write($"[legacy-cloud] could not stand in for the provider (0x{hr:X8}); unlisted folders are kept");
                return new NoConnection();
            }

            public void Dispose() => CfApi.CfDisconnectSyncRoot(_connectionKey);

            private static void CompleteWithNoEntries(IntPtr infoPtr, IntPtr parameters)
            {
                var info = Marshal.PtrToStructure<CfApi.CF_CALLBACK_INFO>(infoPtr);
                var operation = new CfApi.CF_OPERATION_INFO
                {
                    StructSize = (uint)Marshal.SizeOf<CfApi.CF_OPERATION_INFO>(),
                    Type = CfApi.CF_OPERATION_TYPE_TRANSFER_PLACEHOLDERS,
                    ConnectionKey = info.ConnectionKey,
                    TransferKey = info.TransferKey,
                    RequestKey = info.RequestKey,
                    CorrelationVector = info.CorrelationVector,
                };
                var listing = new CfApi.CF_OPERATION_PARAMETERS_TRANSFER_PLACEHOLDERS
                {
                    ParamSize = (uint)Marshal.SizeOf<CfApi.CF_OPERATION_PARAMETERS_TRANSFER_PLACEHOLDERS>(),
                    Flags = CfApi.CF_OPERATION_TRANSFER_PLACEHOLDERS_FLAG_DISABLE_ON_DEMAND_POPULATION,
                    CompletionStatus = 0,
                    PlaceholderTotalCount = 0,
                    PlaceholderArray = IntPtr.Zero,
                    PlaceholderCount = 0,
                };
                var hr = CfApi.CfExecuteTransferPlaceholders(ref operation, ref listing);
                if (hr != 0)
                    DiagLog.Write($"[legacy-cloud] empty listing refused (0x{hr:X8})");
            }

            private sealed class NoConnection : IDisposable
            {
                public void Dispose() { }
            }
        }

        private static class CfApi
        {
            private const string Dll = "cldapi.dll";
            internal const uint CF_PLACEHOLDER_STATE_PLACEHOLDER = 1;
            internal const uint CF_PLACEHOLDER_STATE_IN_SYNC = 8;
            internal const uint CF_PLACEHOLDER_STATE_PARTIAL = 0x10;
            internal const uint CF_PLACEHOLDER_STATE_INVALID = 0xFFFFFFFF;
            internal const int CF_PLACEHOLDER_INFO_BASIC = 0;
            internal const uint CF_PIN_STATE_PINNED = 1;
            internal const uint CF_IN_SYNC_STATE_IN_SYNC = 1;
            internal const int CF_CALLBACK_TYPE_FETCH_PLACEHOLDERS = 3;
            internal const int CF_CALLBACK_TYPE_NONE = unchecked((int)0xFFFFFFFF);
            internal const int CF_OPERATION_TYPE_TRANSFER_PLACEHOLDERS = 4;
            internal const uint CF_OPERATION_TRANSFER_PLACEHOLDERS_FLAG_DISABLE_ON_DEMAND_POPULATION = 2;

            // CF_SYNC_ROOT_PROVIDER_INFO: { CF_SYNC_PROVIDER_STATUS ProviderStatus;
            // WCHAR ProviderName[256]; WCHAR ProviderVersion[256]; }
            internal const int CF_SYNC_ROOT_INFO_PROVIDER = 2;
            internal const int CF_SYNC_ROOT_PROVIDER_INFO_NAME_OFFSET = 4;
            internal const int CF_SYNC_ROOT_PROVIDER_INFO_NAME_BYTES = 256 * 2;
            internal const int CF_SYNC_ROOT_PROVIDER_INFO_SIZE = 4 + 256 * 2 + 256 * 2;

            [StructLayout(LayoutKind.Sequential, Pack = 8)]
            internal struct CF_PLACEHOLDER_BASIC_INFO
            {
                public uint PinState;
                public uint InSyncState;
                public long FileId;
                public long SyncRootFileId;
                public uint FileIdentityLength;
                public byte FileIdentity;
            }

            [StructLayout(LayoutKind.Sequential, Pack = 8)]
            internal struct CF_CALLBACK_REGISTRATION
            {
                public int Type;
                public IntPtr Callback;
            }

            [UnmanagedFunctionPointer(CallingConvention.StdCall)]
            internal delegate void CfCallback(IntPtr callbackInfo, IntPtr callbackParameters);

            [StructLayout(LayoutKind.Sequential, Pack = 8)]
            internal struct CF_CALLBACK_INFO
            {
                public uint StructSize;
                public long ConnectionKey;
                public IntPtr CallbackContext;
                public IntPtr VolumeGuidName;
                public IntPtr VolumeDosName;
                public uint VolumeSerialNumber;
                public long SyncRootFileId;
                public IntPtr SyncRootIdentity;
                public uint SyncRootIdentityLength;
                public long FileId;
                public long FileSize;
                public IntPtr FileIdentity;
                public uint FileIdentityLength;
                public IntPtr NormalizedPath;
                public long TransferKey;
                public byte PriorityHint;
                public IntPtr CorrelationVector;
                public IntPtr ProcessInfo;
                public long RequestKey;
            }

            [StructLayout(LayoutKind.Sequential, Pack = 8)]
            internal struct CF_OPERATION_INFO
            {
                public uint StructSize;
                public int Type;
                public long ConnectionKey;
                public long TransferKey;
                public IntPtr CorrelationVector;
                public IntPtr SyncStatus;
                public long RequestKey;
            }

            [StructLayout(LayoutKind.Sequential, Pack = 8)]
            internal struct CF_OPERATION_PARAMETERS_TRANSFER_PLACEHOLDERS
            {
                public uint ParamSize;
                private uint _pad;
                public uint Flags;
                public int CompletionStatus;
                public long PlaceholderTotalCount;
                public IntPtr PlaceholderArray;
                public uint PlaceholderCount;
                public uint EntriesProcessed;
            }

            [DllImport(Dll, CharSet = CharSet.Unicode, ExactSpelling = true)]
            internal static extern int CfConnectSyncRoot(
                string syncRootPath, [In] CF_CALLBACK_REGISTRATION[] callbackTable, IntPtr callbackContext,
                uint connectFlags, out long connectionKey);

            [DllImport(Dll, ExactSpelling = true)]
            internal static extern int CfDisconnectSyncRoot(long connectionKey);

            [DllImport(Dll, EntryPoint = "CfExecute", ExactSpelling = true)]
            internal static extern int CfExecuteTransferPlaceholders(
                ref CF_OPERATION_INFO opInfo, ref CF_OPERATION_PARAMETERS_TRANSFER_PLACEHOLDERS opParams);

            [DllImport(Dll, CharSet = CharSet.Unicode, ExactSpelling = true)]
            internal static extern int CfUnregisterSyncRoot(string syncRootPath);

            [DllImport(Dll, CharSet = CharSet.Unicode, ExactSpelling = true)]
            internal static extern int CfGetSyncRootInfoByPath(
                string filePath, int infoClass, [Out] byte[] infoBuffer, uint infoBufferLength, out uint returnedLength);

            [DllImport(Dll, ExactSpelling = true)]
            internal static extern uint CfGetPlaceholderStateFromAttributeTag(uint fileAttributes, uint reparseTag);

            [DllImport(Dll, ExactSpelling = true)]
            internal static extern int CfGetPlaceholderInfo(
                SafeFileHandle fileHandle, int infoClass, IntPtr infoBuffer, uint infoBufferLength, out uint returnedLength);
        }

        private static class Win32
        {
            private const uint FILE_READ_ATTRIBUTES = 0x80;
            private const uint DELETE = 0x00010000;
            private const uint FILE_SHARE_NONE = 0;
            private const uint OPEN_EXISTING = 3;
            private const uint FILE_FLAG_BACKUP_SEMANTICS = 0x02000000;
            private const uint FILE_FLAG_OPEN_REPARSE_POINT = 0x00200000;
            private const int FileDispositionInfo = 4;
            private const int FileAttributeTagInfo = 9;

            [StructLayout(LayoutKind.Sequential)]
            private struct FILE_ATTRIBUTE_TAG_INFO
            {
                public uint FileAttributes;
                public uint ReparseTag;
            }

            [StructLayout(LayoutKind.Sequential)]
            private struct FILE_DISPOSITION_INFO
            {
                public byte DeleteFile;
            }

            [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true, ExactSpelling = true)]
            private static extern SafeFileHandle CreateFileW(
                string fileName, uint desiredAccess, uint shareMode, IntPtr securityAttributes,
                uint creationDisposition, uint flagsAndAttributes, IntPtr templateFile);

            [DllImport("kernel32.dll", SetLastError = true, ExactSpelling = true)]
            private static extern bool GetFileInformationByHandleEx(
                SafeFileHandle file, int infoClass, ref FILE_ATTRIBUTE_TAG_INFO info, uint bufferSize);

            [DllImport("kernel32.dll", SetLastError = true, ExactSpelling = true)]
            private static extern bool SetFileInformationByHandle(
                SafeFileHandle file, int infoClass, ref FILE_DISPOSITION_INFO info, uint bufferSize);

            /// <summary>Opens the reparse point itself, never the placeholder's
            /// data, so nothing hydrates.</summary>
            internal static SafeFileHandle OpenReparsePoint(string path)
            {
                var handle = CreateFileW(
                    path, FILE_READ_ATTRIBUTES | DELETE, FILE_SHARE_NONE, IntPtr.Zero, OPEN_EXISTING,
                    FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT, IntPtr.Zero);
                if (handle.IsInvalid)
                    throw new IOException($"CreateFileW failed ({Marshal.GetLastWin32Error()}) for {path}");
                return handle;
            }

            internal static (uint Attributes, uint ReparseTag) ReadAttributeTag(SafeFileHandle handle, string path)
            {
                var info = new FILE_ATTRIBUTE_TAG_INFO();
                if (!GetFileInformationByHandleEx(
                        handle, FileAttributeTagInfo, ref info, (uint)Marshal.SizeOf<FILE_ATTRIBUTE_TAG_INFO>()))
                    throw new IOException($"GetFileInformationByHandleEx failed ({Marshal.GetLastWin32Error()}) for {path}");
                return (info.FileAttributes, info.ReparseTag);
            }

            internal static bool MarkForDeletion(SafeFileHandle handle)
            {
                var disposition = new FILE_DISPOSITION_INFO { DeleteFile = 1 };
                return SetFileInformationByHandle(
                    handle, FileDispositionInfo, ref disposition, (uint)Marshal.SizeOf<FILE_DISPOSITION_INFO>());
            }
        }
    }
}
