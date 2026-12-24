package dev.rustylink.android.data

import android.content.Context
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import android.system.Os
import android.system.OsConstants
import java.io.File
import java.io.FileOutputStream
import java.net.URLConnection
import java.util.UUID

/**
 * Resolves Android content URI metadata without a size cap.
 *
 * For seekable providers the detached file descriptor is handed directly to
 * Rust (zero extra storage copy). Non-seekable providers are streamed in
 * 64 KiB chunks into a temporary cache file that the caller deletes in
 * `finally`.
 */
object FileUriReader {
    data class ResolvedFile(
        val fileName: String,
        val mimeType: String,
        val totalBytes: Long,
        val detachedFd: Int? = null,
        val stagedPath: String? = null,
    )

    fun resolve(context: Context, uri: Uri): Result<ResolvedFile> = runCatching {
        val resolver = context.contentResolver
        var displayName = "shared_file.bin"
        var declaredSize = -1L

        resolver.query(
            uri,
            arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE),
            null,
            null,
            null,
        )?.use { cursor ->
            if (cursor.moveToFirst()) {
                val nameIdx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                val sizeIdx = cursor.getColumnIndex(OpenableColumns.SIZE)
                if (nameIdx >= 0) {
                    cursor.getString(nameIdx)?.takeIf { it.isNotBlank() }?.let {
                        displayName = sanitizeFileName(it)
                    }
                }
                if (sizeIdx >= 0 && !cursor.isNull(sizeIdx)) {
                    declaredSize = cursor.getLong(sizeIdx)
                }
            }
        }

        val mimeType = resolver.getType(uri)
            ?: URLConnection.guessContentTypeFromName(displayName)
            ?: "application/octet-stream"

        val pfd = runCatching { resolver.openFileDescriptor(uri, "r") }.getOrNull()
        if (pfd != null) {
            val statSize = runCatching { pfd.statSize }.getOrDefault(-1L)
            val totalBytes = if (statSize >= 0L) statSize else declaredSize
            if (isSeekable(pfd) && totalBytes >= 0L) {
                val detachedFd = pfd.detachFd()
                return@runCatching ResolvedFile(
                    fileName = displayName,
                    mimeType = mimeType,
                    totalBytes = totalBytes,
                    detachedFd = detachedFd,
                )
            }
            runCatching { pfd.close() }
        }

        // Non-seekable or unknown size: stage to cache in 64 KiB chunks.
        val outgoingDir = File(context.cacheDir, "outgoing").apply { mkdirs() }
        val tempFile = File(outgoingDir, UUID.randomUUID().toString())
        var total = 0L
        try {
            val input = resolver.openInputStream(uri)
                ?: error("Unable to open input stream for $uri")
            val buf = ByteArray(CHUNK_BYTES)
            input.use { stream ->
                FileOutputStream(tempFile).use { out ->
                    while (true) {
                        val read = stream.read(buf)
                        if (read <= 0) break
                        out.write(buf, 0, read)
                        total += read.toLong()
                    }
                }
            }
        } catch (err: Throwable) {
            tempFile.delete()
            throw err
        }

        ResolvedFile(
            fileName = displayName,
            mimeType = mimeType,
            totalBytes = total,
            stagedPath = tempFile.absolutePath,
        )
    }

    private fun isSeekable(pfd: ParcelFileDescriptor): Boolean = try {
        Os.lseek(pfd.fileDescriptor, 0L, OsConstants.SEEK_CUR) >= 0L
    } catch (_: Throwable) {
        false
    }

    private fun sanitizeFileName(raw: String): String {
        val base = raw.substringAfterLast('/').substringAfterLast('\\')
        return base.ifBlank { "shared_file.bin" }
    }

    private const val CHUNK_BYTES = 64 * 1024
}
