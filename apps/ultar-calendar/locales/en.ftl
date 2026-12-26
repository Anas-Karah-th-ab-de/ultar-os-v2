# Texts of the calendar app. Arabic is the reference.
app.calendar.name = Calendar
app.calendar.desc = The month and what comes next, new events and series, reminders; reads and writes iCalendar files.

calendar.month = {month} {year}
calendar.hijri = {month} {year} AH
calendar.prev = Previous month
calendar.next = Next month
calendar.today = Today
calendar.new = New event
calendar.more = Files
calendar.read = Open a calendar file…
calendar.write = Save all events as a file…
calendar.today_is = Today, {date}
calendar.tomorrow_is = Tomorrow, {date}
calendar.near = {weekday}, {day} {month}
calendar.spoken = {when}, {title}
calendar.count = {count ->
    [one] 1 event
   *[other] {count} events
}
calendar.none = No events
calendar.none.text = Nothing takes place on this day.
calendar.more_events = There are more events after these. Choose a later day in the month.
calendar.all_day = All day
calendar.from_to = {from}–{to}
calendar.from = From {from}
calendar.until = Until {to}
calendar.untitled = Untitled

calendar.span.whole = {day}, all day
calendar.span.days = {day} to {last}
calendar.span.at = {day}, {from}
calendar.span.day = {day}, {from}–{to}
calendar.span.over = {day}, {from} to {last}, {to}
calendar.zone = Times in {zone}
calendar.event.reminder = Reminder: {when}
calendar.event.place = Place: {text}
calendar.event.note = Note: {text}

calendar.close = Close
calendar.cancel = Cancel
calendar.edit = Edit
calendar.remove = Delete
calendar.export = Save as a file…
calendar.undo = Undo
calendar.removed = The event is deleted.
calendar.saved_file = The file is saved.
calendar.nothing = There are no events in the calendar.
calendar.imported = {count ->
    [0] Nothing changed.
    [one] 1 event was added.
   *[other] {count} events were added.
}

calendar.which.edit = Edit a repeating event
calendar.which.remove = Delete a repeating event
calendar.which.text = “{name}” repeats. Do you mean only {day} or all events?
calendar.which.one = Only this event
calendar.which.all = All events

calendar.form.new = New event
calendar.form.edit = Edit event
calendar.keep = Save
calendar.leave = Save the event?
calendar.leave.text = What you typed is not saved yet.
calendar.leave.named = “{name}” is not saved yet.
calendar.leave.back = Back
calendar.leave.discard = Discard
calendar.field.title = Title
calendar.field.all_day = All day
calendar.field.from = Start
calendar.field.from_time = Start time
calendar.field.to = End
calendar.field.to_time = End time
calendar.field.repeat = Repeat
calendar.field.ends = Series ends
calendar.field.until = Last day
calendar.field.month = Choose in the month
calendar.field.reminder = Reminder
calendar.field.place = Place
calendar.field.note = Note

calendar.repeat.never = Never
calendar.repeat.daily = Every day
calendar.repeat.weekly = Every week
calendar.repeat.second = Every two weeks
calendar.repeat.monthly = Every month
calendar.repeat.yearly = Every year
calendar.repeat.other = As in the original
calendar.repeats_until = {how}, until {day}
calendar.ends.never = Never
calendar.ends.day = On a day

calendar.remind.none = None
calendar.remind.start = At the start
calendar.remind.day = On the same day at 9:00
calendar.remind.day_before = The day before at 9:00
calendar.remind.other = At a time of its own
calendar.remind.minutes = {count ->
    [one] 1 minute before
   *[other] {count} minutes before
}
calendar.remind.hours = {count ->
    [one] 1 hour before
   *[other] {count} hours before
}
calendar.remind.days = {count ->
    [one] 1 day before
   *[other] {count} days before
}
calendar.remind.weeks = {count ->
    [one] 1 week before
   *[other] {count} weeks before
}

calendar.fault.title = Enter a title.
calendar.fault.time = The start is not a time. Write it like 9:30.
calendar.fault.end = The end is not a time, or it is before the start.
calendar.fault.end_day = The end is before the start or more than a year after it.
calendar.fault.day = That is not a day. Write it like {day}.
calendar.fault.until = The series ends before it begins.
calendar.fault.other = The event cannot be saved like this. Shorten the texts.

calendar.file.title = Events from “{name}”
calendar.file.from = From {name}
calendar.file.events = Events in the file
calendar.file.take = {count ->
    [one] Add the event
   *[other] Add {count} events
}
calendar.file.apply = Apply
calendar.file.more = {count ->
    [one] and 1 more
   *[other] and {count} more
}
calendar.file.cancelled = {count ->
    [one] 1 event was called off and will be deleted from your calendar.
   *[other] {count} events were called off and will be deleted from your calendar.
}
calendar.file.refused = {count ->
    [one] 1 event could not be read.
   *[other] {count} events could not be read.
}
calendar.file.unreadable = This is not a calendar file, or it is damaged.
calendar.file.empty = There are no events in this file.

calendar.error.unavailable = The calendar service does not answer right now. Nothing was changed.
calendar.error.gone = This event no longer exists.
calendar.error.file = The file could not be written.
