Read the file of one attachment, not only its metadata. An image comes back as
an image block, text as text, anything else as base64 in a data URL. Use it to
look at a screenshot attached to a task instead of searching the disk for the
file. An attachment is at most 20 MB and a big one costs a lot of context, so
check size in attachments_list first. A file too big to read can be downloaded
from /media/{id} of this server instead.
