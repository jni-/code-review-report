// Renders ../report.review.json with the IntelliJ plugin's HtmlReviewBuilderV2,
// to produce ../report.html for the OpenIDEA port's golden test (see
// "Report golden test" in openidea/README.md). Not part of either build.
//
// Arguments: <review.json> <project name> <report.html out> <escape.json out>.
// The footer date is replaced by DATE. escape.json shows how Jackson escapes
// control characters, which `.review.json` round trips depend on.
package golden

import ca.ulaval.glo4002.codereview.app.infra.html.HtmlReviewBuilderV2
import ca.ulaval.glo4002.codereview.app.infra.json.configuredMapper
import ca.ulaval.glo4002.codereview.app.model.*
import com.fasterxml.jackson.databind.JsonNode
import com.intellij.openapi.vfs.VirtualFile
import com.intellij.openapi.vfs.VirtualFileSystem
import java.io.File
import java.io.InputStream
import java.io.OutputStream
import java.util.UUID

class FakeFile(private val relative: String) : VirtualFile() {
    override fun getName() = relative.substringAfterLast('/')
    override fun getFileSystem(): VirtualFileSystem = throw UnsupportedOperationException()
    override fun getPath() = relative
    override fun isWritable() = false
    override fun isDirectory() = false
    override fun isValid() = true
    override fun getParent(): VirtualFile? = null
    override fun getChildren(): Array<VirtualFile> = emptyArray()
    override fun getOutputStream(requestor: Any?, newModificationStamp: Long, newTimeStamp: Long): OutputStream = throw UnsupportedOperationException()
    override fun contentsToByteArray() = ByteArray(0)
    override fun getTimeStamp() = 0L
    override fun getLength() = 0L
    override fun refresh(asynchronous: Boolean, recursive: Boolean, postRunnable: Runnable?) {}
    override fun getInputStream(): InputStream = throw UnsupportedOperationException()
}

fun context(n: JsonNode) =
    LineCommentContext(FakeFile(n["fileRelativePath"].asText()), n["lineStart"].asInt(), n["lineEnd"].asInt(), n["snippet"].asText())

fun main(args: Array<String>) {
    val json = configuredMapper.readTree(File(args[0]))
    val review = Review(UUID.fromString(json["id"].asText()))
    json["lineComments"].forEach {
        review.lineComments += LineComment(it["comment"].asText(), it["isImportant"].asBoolean(), context(it), UUID.fromString(it["id"].asText()))
    }
    json["repeatedComments"].forEach {
        review.repeatedComments += RepeatedComment(it["comment"].asText(), it["isImportant"].asBoolean(), it["examples"].map(::context).toMutableList(), UUID.fromString(it["id"].asText()))
    }
    json["generalComments"].forEach {
        review.generalComments += GeneralComment(it["comment"].asText(), it["isImportant"].asBoolean(), UUID.fromString(it["id"].asText()))
    }
    val html = HtmlReviewBuilderV2(args[1]).build(review)
        .replace(Regex("on \\d{4}-\\d{2}-\\d{2} \\d{2}:\\d{2}</p>"), "on DATE</p>")
    File(args[2]).writeText(html)
    File(args[3]).writeText(configuredMapper.writeValueAsString(mapOf("s" to "a\u001Bb\u0001c\u007Fd e")))
}
