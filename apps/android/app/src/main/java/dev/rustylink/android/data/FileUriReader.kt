package dev.rustylink.android.data

import android.content.ContentResolver
import android.net.Uri
import android.provider.OpenableColumns
import java.io.ByteArrayOutputStream

/**
 * Resolves metadata and reads bytes from Android content URIs while enforcing
 * the Tier 1 100 MB `TransferLimits.max_file_size` guard before loading into memory.
 */
object FileUriReader {
    const val MAX_TRANSFER_BYTES: Long = 100L * 1024L * 1024L

    data class ResolvedFile(
        val fileName: String,
        val bytes: ByteArray,
    )

    fun readChecked(resolver: ContentResolver, uri: Uri): Result<ResolvedFile> = runCatching {
        var displayName = "shared_file.bin"
        var declaredSize = -1L

        resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)
            ?.use { cursor ->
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

        if (declaredSize > MAX_TRANSFER_BYTES) {
            error("File '$displayName' (${declaredSize / (1024 * 1024)} MB) exceeds the 100 MB Tier 1 limit.")
        }

        val input = resolver.openInputStream(uri)
            ?: error("Unable to open input stream for $uri")

        val out = ByteArrayOutputStream()
        val buf = ByteArray(64 * 1024)
        var total = 0L
        input.use { stream ->
            while (true) {
                val read = stream.read(buf)
                if (read <= 0) break
                total += read
                if (total > MAX_TRANSFER_BYTES) {
                    error("File '$displayName' exceeds the 100 MB Tier 1 limit.")
                }
                out.write(buf, 0, read)
            }
        }

        ResolvedFile(fileName = displayName, bytes = out.toByteArray())
    }

    private fun sanitizeFileName(raw: String): String {
        val base = raw.substringAfterLast('/').substringAfterLast('\\')
        return base.ifBlank { "shared_file.bin" }
    }
}
