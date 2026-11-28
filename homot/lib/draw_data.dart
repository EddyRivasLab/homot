/* draw_data.dart: routines and widgets to render HMMER-generated data objects in the GUI.
 * Contents:
 * - DrawDomains: draws a representation of the domains that a sequence contains
 * - DomainPainter: custom painter object that draws domains
 * - DrawHit: Displays the data for a single hit 
 * - DrawCategory: Displays the data for a category of hits
NPC: 4/23/25 [The Cushy Office]
*/

import 'dart:math';
import 'package:material_ui/material_ui.dart';
import 'package:homot/src/rust/api/graph.dart';
import 'package:homot/main.dart';
import 'package:homot/pages.dart';
import 'package:provider/provider.dart';
import "package:go_router/go_router.dart";
import 'package:patterns_canvas/patterns_canvas.dart';

const edgePad =
    3.0; // padding to leave at the edge of the screen when drawing a hit
const legendIndent =
    6.0; // space between the left edge of a card and the legend text

double pixelsPerResidue(
  int maxLength,
  TextTheme textTheme,
  BuildContext context,
) {
  double textWidth;
  (textWidth, _) = _calcLegendDimensions(textTheme);

  double screenWidth = MediaQuery.sizeOf(context).width;
  return (screenWidth - textWidth) / maxLength;
}

String _itypeToString(IEntryType iType) {
  switch (iType) {
    case IEntryType.superfamily:
      return "Superfamily";
    case IEntryType.family:
      return "Family";
    case IEntryType.domain:
      return "Domain";
    case IEntryType.repeat:
      return "Repeat";
    case IEntryType.site:
      return "Site";
    case IEntryType.other:
      return "Other";
  }
}

// The label drawn inside a domain. Used by the painter and by the width
// calculations so that they always measure the same text.
String domainLabel(
  Domain domain,
  bool pfamNames,
  ShowInterproIdEnum showInterproIdAs,
) {
  if (domain.source != AnnotationType.interpro) {
    return domain.name;
  }
  if (domain.iType == IEntryType.domain && pfamNames && domain.pfamName != "") {
    return domain.pfamName;
  }
  switch (showInterproIdAs) {
    case ShowInterproIdEnum.id:
      return domain.name;
    case ShowInterproIdEnum.shortName:
      return domain.ipShort != "" ? domain.ipShort : domain.name;
    case ShowInterproIdEnum.longName:
      return domain.ipLong != "" ? domain.ipLong : domain.name;
  }
}

(double, double) _calcLegendDimensions(TextTheme textTheme) {
  // The easiest way to get the dimensions of some
  // text seems to be to try rendering them and then measure the result.
  TextPainter testPainter = TextPainter(
    textAlign: TextAlign.start,
    textDirection: TextDirection.ltr,
  );
  testPainter.text = TextSpan(
    text: "Domains\nStructure\nQuery\nHomology\nSequence ",
    style: textTheme.bodyMedium,
  );

  testPainter.layout();
  // The legend width includes its indent, so everything drawn to the right of
  // the legend (domains, buttons, sequence) shifts over along with it.
  return (testPainter.width + legendIndent, testPainter.preferredLineHeight);
}

void _addButton(
  List<Widget> buttons,
  double top,
  double bottom,
  double left,
  double right,
  Domain domain,
  bool query,
  int seqLength,
  double seqEvalue,
  bool usePfamNames,
  BuildContext context,
) {
  String tooltipText;
  if (domain.source == AnnotationType.interpro) {
    tooltipText = "${_itypeToString(domain.iType)}:";
    if (domain.iType == IEntryType.domain &&
        usePfamNames &&
        domain.pfamName != "") {
      tooltipText += " ${domain.pfamName}";
    } else {
      tooltipText += " ${domain.name}";
    }
    if (domain.ipShort != "") {
      tooltipText += "\nInterPro Short Name: ${domain.ipShort}";
    } else {
      tooltipText += "\nInterPro Short Name: none";
    }
    if (domain.ipLong != "") {
      tooltipText += "\nInterPro Long Name: ${domain.ipLong}";
    } else {
      tooltipText += "\nInterPro Long Name: none";
    }
    tooltipText += "\nDescription: ${domain.description}";
    tooltipText += "\nTarget sequence length: $seqLength";

    tooltipText +=
        "\n${_itypeToString(domain.iType)} occupied sequence positions ${domain.seqStart}-${domain.seqEnd}";
  } else {
    if (query) {
      tooltipText = "Query: ${domain.name}";
      if (!domain.fromBlast) {
        tooltipText +=
            "\nDomain E-value: ${domain.domEvalue.toStringAsExponential(2)}";
      }
      tooltipText +=
          "\nSequence e-value: ${seqEvalue.toStringAsExponential(2)}";
      tooltipText += "\nTarget sequence length: $seqLength";
      if (!domain.fromBlast) {
        tooltipText += "\nDomain HMM length: ${domain.hmmLength}";
      }
      tooltipText +=
          "\nQuery matched sequence positions ${domain.seqStart}-${domain.seqEnd}";
      if (!domain.fromBlast) {
        tooltipText +=
            "\nDomain matched HMM positions ${domain.hmmStart}-${domain.hmmEnd}";
      }
    } else {
      // An annotation from the database, not a search hit, so describe it in
      // its own terms rather than the query's.
      tooltipText = "Domain: ${domain.name}";
      tooltipText += "\nDescription: ${domain.description}";
      // The placeholder for sequences missing from the annotation database
      // has no real e-value (the Rust side uses f64::MAX) or HMM data.
      final bool hasHmmData =
          !domain.fromBlast && domain.domEvalue < double.maxFinite;
      if (hasHmmData) {
        tooltipText +=
            "\nAnnotation E-value: ${domain.domEvalue.toStringAsExponential(2)}";
      }
      // seqEvalue is the search hit's e-value, not this annotation's
      tooltipText +=
          "\nSearch hit e-value for this sequence: ${seqEvalue.toStringAsExponential(2)}";
      tooltipText += "\nTarget sequence length: $seqLength";
      if (hasHmmData) {
        tooltipText += "\nDomain HMM length: ${domain.hmmLength}";
      }
      tooltipText +=
          "\nDomain occupies sequence positions ${domain.seqStart}-${domain.seqEnd}";
      if (hasHmmData) {
        tooltipText +=
            "\nDomain matches HMM positions ${domain.hmmStart}-${domain.hmmEnd}";
      }
    }
  }
  buttons.add(
    Positioned(
      top: top,
      //bottom: bottom,
      left: left,
      //right: right,
      child: Tooltip(
        message: tooltipText,
        textStyle: Theme.of(context).textTheme.bodyMedium!.copyWith(
          color: Theme.of(context).colorScheme.onSurface,
        ),
        child: Container(
          width: right - left,
          height: bottom - top,
          color: Colors.transparent,
        ),
      ),
    ),
  );
}

/// DrawDomains: draws a representation of the domains that a sequence contains
typedef DCoord = ({int domain, int start, int end});

class DrawDomains extends StatelessWidget {
  const DrawDomains({
    super.key,
    required this.context,
    required this.sequence,
    required this.length,
    required this.domains,
    required this.width,
    required this.queries,
    required this.searchdata,
    required this.seqLength,
    required this.seqEvalue,
    required this.allDomains,
    required this.pixelsPerResidue,
  });

  //final List<Domain> domains;
  final BuildContext context;
  final String sequence;
  final int length;
  final List<Domain> domains;
  final double width;
  final List<Domain> queries;
  final SearchData searchdata;
  final int seqLength;
  final double seqEvalue;
  final bool allDomains;
  final double pixelsPerResidue;
  List<List<int>> _mapDomainsToRows(List<Domain> domains) {
    List<List<DCoord>> lines = [[]];
    int whichDomain = 0;
    final bool showSuperfamilies =
        Provider.of<HSettings>(context, listen: false).showInterproSuperfamily;
    final bool showFamilies =
        Provider.of<HSettings>(context, listen: false).showInterproFamily;
    final bool showDomains =
        Provider.of<HSettings>(context, listen: false).showInterproDomain;
    final bool showRepeats =
        Provider.of<HSettings>(context, listen: false).showInterproRepeat;
    final bool showSites =
        Provider.of<HSettings>(context, listen: false).showInterproSite;
    final bool showOther =
        Provider.of<HSettings>(context, listen: false).showInterproOther;
    for (var domain in domains) {
      whichDomain +=
          1; // increment here so that this gets incremented even when we skip a domain
      // means we have to subtract one from the domain number when we insert, though.
      if (domain.source == AnnotationType.interpro) {
        // This is an InterPro domain; see if we should show it
        if (domain.iType == IEntryType.superfamily && !showSuperfamilies) {
          continue;
        }
        if (domain.iType == IEntryType.family && !showFamilies) continue;
        if (domain.iType == IEntryType.domain && !showDomains) continue;
        if (domain.iType == IEntryType.repeat && !showRepeats) continue;
        if (domain.iType == IEntryType.site && !showSites) continue;
        if (domain.iType == IEntryType.other && !showOther) continue;
      }

      bool foundSpot = false;
      //print("Placing domain ${domain.name} at ${domain.seqStart}-${domain.seqEnd} ");
      for (var i = 0; i < lines.length; i++) {
        // first, see if the domain fits at the beginning of the row
        if (lines[i].isEmpty || domain.seqEnd < lines[i][0].start) {
          lines[i].insert(0, (
            domain: whichDomain - 1,
            start: domain.seqStart,
            end: domain.seqEnd,
          ));
          foundSpot = true;
          break;
        }
        // then, see if it fits at the end
        if (domain.seqStart > lines[i][lines[i].length - 1].end) {
          // fits at the end of the row
          lines[i].add((
            domain: whichDomain - 1,
            start: domain.seqStart,
            end: domain.seqEnd,
          ));
          foundSpot = true;
          break;
        }
        // If it doesn't fit at the start or the end, see if it fits between existing ones
        for (var j = 0; j < lines[i].length - 1; j++) {
          if (domain.seqStart > lines[i][j].end &&
              domain.seqEnd < lines[i][j + 1].start) {
            // fits between items j and J+1
            lines[i].insert(j + 1, (
              domain: whichDomain - 1,
              start: domain.seqStart,
              end: domain.seqEnd,
            ));
            foundSpot = true;
            break;
          }
        }
        if (foundSpot) {
          break;
        }
      }
      // if we get here without finding a spot, we need to start a new row
      if (!foundSpot) {
        lines.add([
          (domain: whichDomain - 1, start: domain.seqStart, end: domain.seqEnd),
        ]);
      }
    }
    List<List<int>> retval = [];
    for (var i = 0; i < lines.length; i++) {
      retval.add([]);
      for (var j = 0; j < lines[i].length; j++) {
        // add the row number to the domain
        retval[i].add(lines[i][j].domain);
      }
    }

    return retval;
  }

  @override
  Widget build(BuildContext context) {
    //  print("DrawDomains called with length = $length and width = $width");
    double textHeight, textWidth;
    (textWidth, textHeight) = _calcLegendDimensions(
      Theme.of(context).textTheme,
    );
    var newDomains = List<Domain>.from(domains);
    // Sort the domains by start position

    var domainRows = _mapDomainsToRows(newDomains);
    var queryRows = _mapDomainsToRows(queries);
    // now, figure out how many lines are needed for the queries.  This is harder,
    // because they aren't pre-sorted
    final layout = _computeVerticalLayout(
      Theme.of(context).textTheme,
      allDomains,
      domainRows.length,
      queryRows.length,
      textHeight,
    );
    //print("width = $width textWidth = $textWidth length = $length");
    List<Widget> buttons = createButtons(
      newDomains,
      domainRows,
      width,
      textWidth,
      textHeight,
      layout,
      queries,
      queryRows,
      seqLength,
      seqEvalue,
      context,
      pixelsPerResidue,
    );
    var myPainter = DomainPainter(
      context: context,
      domains: newDomains,
      domainRows: domainRows,
      totalWidth: width,
      widthOffset: textWidth,
      heightPerLine: textHeight,
      layout: layout,
      queries: queries,
      queryRows: queryRows,
      searchdata: searchdata,
      textTheme: Theme.of(context).textTheme,
      colorScheme: Theme.of(context).colorScheme,
      allDomains: allDomains,
      pixelsPerResidue: pixelsPerResidue,
    );
    return Stack(
      children:
          <Widget>[
            CustomPaint(
              size: Size(width, layout.totalHeight),
              painter: myPainter,
            ),
          ] +
          buttons,
    );
  }
}

const double lineSpace = 1.4;

// Vertical positions of the two sections (domain structure and query homology)
// of a DrawDomains widget. Computed once in build() and shared by the painter
// and createButtons so that the drawing and the tap targets always line up.
class DomainVerticalLayout {
  final double structureTextTop; // top of the structure legend text
  final double structureTop; // startHeight for the structure rows
  final double queryTextTop; // top of the query legend text
  final double queryTop; // startHeight for the query rows
  final double totalHeight;
  const DomainVerticalLayout(
    this.structureTextTop,
    this.structureTop,
    this.queryTextTop,
    this.queryTop,
    this.totalHeight,
  );
}

const TextHeightBehavior _legendHeightBehavior = TextHeightBehavior(
  applyHeightToFirstAscent: false,
  applyHeightToLastDescent: false,
  leadingDistribution: TextLeadingDistribution.even,
);

String _structureLegend(bool allDomains) =>
    allDomains ? "Sequence\nDomains" : "Domain\nStructure";
const String _queryLegend = "Query\nHomology";

double _legendHeight(TextTheme textTheme, String text) {
  final painter = TextPainter(
    textAlign: TextAlign.start,
    textDirection: TextDirection.ltr,
    textHeightBehavior: _legendHeightBehavior,
    text: TextSpan(text: text, style: textTheme.bodyMedium),
  )..layout();
  return painter.height;
}

// Each section is as tall as the larger of its legend text and its rows; the
// smaller of the two is vertically centered within the section.
DomainVerticalLayout _computeVerticalLayout(
  TextTheme textTheme,
  bool allDomains,
  int structureRows,
  int queryRows,
  double heightPerLine,
) {
  final double structureText = _legendHeight(
    textTheme,
    _structureLegend(allDomains),
  );
  final double structureRowsHeight = structureRows * lineSpace * heightPerLine;
  final double structureBlock = max(structureText, structureRowsHeight);

  final double queryText = _legendHeight(textTheme, _queryLegend);
  final double queryRowsHeight = queryRows * lineSpace * heightPerLine;
  final double queryBlock = max(queryText, queryRowsHeight);

  // Empty space below the query section so the legend text doesn't run into
  // the bottom edge of the enclosing card (whose rounded corner clips it).
  final double bottomPad = (lineSpace - 1) / 2 * heightPerLine;

  return DomainVerticalLayout(
    (structureBlock - structureText) / 2,
    (structureBlock - structureRowsHeight) / 2,
    structureBlock + (queryBlock - queryText) / 2,
    structureBlock + (queryBlock - queryRowsHeight) / 2,
    structureBlock + queryBlock + bottomPad,
  );
}

// Top of the drawn domain rect for row i of a section that starts at sectionTop.
double _rectTop(double sectionTop, int i, double heightPerLine) =>
    sectionTop +
    i * lineSpace * heightPerLine +
    (lineSpace - 1) / 2 * heightPerLine;

List<Widget> createButtons(
  final List<Domain> domains,
  final List<List<int>> domainRows,
  final double totalWidth,
  final double widthOffset,
  final double heightPerLine,
  final DomainVerticalLayout layout,
  final List<Domain> queries,
  final List<List<int>> queryRows,
  final int seqLength,
  final double seqEvalue,
  final BuildContext context,
  final double pixelsPerResidue,
) {
  List<Widget> buttons = [];

  for (var i = 0; i < domainRows.length; i++) {
    for (var j = 0; j < domainRows[i].length; j++) {
      final domain = domains[domainRows[i][j]];
      final double start = domain.seqStart * pixelsPerResidue + widthOffset;
      final double end = domain.seqEnd * pixelsPerResidue + widthOffset;
      final double domainWidth = end - start;
      final double top = _rectTop(layout.structureTop, i, heightPerLine);
      _addButton(
        buttons,
        top,
        top + heightPerLine,
        start,
        start + domainWidth,
        domain,
        false,
        seqLength,
        seqEvalue,
        Provider.of<HSettings>(context, listen: false).showNamesFrom ==
            ShowNamesFrom.pfam,
        context,
      );
    }
  }
  for (var i = 0; i < queryRows.length; i++) {
    for (var j = 0; j < queryRows[i].length; j++) {
      final query = queries[queryRows[i][j]];
      final double start = query.seqStart * pixelsPerResidue + widthOffset;
      final double end = query.seqEnd * pixelsPerResidue + widthOffset;
      final double domainWidth = end - start;
      final double top = _rectTop(layout.queryTop, i, heightPerLine);
      _addButton(
        buttons,
        top,
        top + heightPerLine,
        start,
        start + domainWidth,
        query,
        true,
        seqLength,
        seqEvalue,
        Provider.of<HSettings>(context, listen: false).showNamesFrom ==
            ShowNamesFrom.pfam,
        context,
      );
    }
  }
  return buttons;
}

class DomainPainter extends CustomPainter {
  final BuildContext context;
  final List<Domain> domains;
  final List<List<int>> domainRows;
  final double totalWidth;
  final double widthOffset;
  final double heightPerLine;
  final DomainVerticalLayout layout;
  final List<Domain> queries;
  final List<List<int>> queryRows;
  final SearchData searchdata;
  final TextTheme textTheme;
  final ColorScheme colorScheme;
  final bool allDomains;
  final double pixelsPerResidue;

  DomainPainter({
    required this.context,
    required this.domains,
    required this.domainRows,
    required this.totalWidth,
    required this.widthOffset,
    required this.heightPerLine,
    required this.layout,
    required this.queries,
    required this.queryRows,
    required this.searchdata,
    required this.textTheme,
    required this.colorScheme,
    required this.allDomains,
    required this.pixelsPerResidue,
  });

  void _drawDomains(
    BuildContext context,
    Canvas canvas,
    Paint paint,
    List<Domain> domains,
    List<List<int>> domainRows,
    double startHeight,
    TextTheme textTheme,
    Size size,
    double endWidth,
    bool query,
    double pixelsPerResidue,
  ) {
    List<double> lastEnds = List<double>.filled(domainRows.length, widthOffset);
    bool addPatterns =
        Provider.of<HSettings>(context, listen: false).addPatterns;
    bool pfamNames =
        Provider.of<HSettings>(context, listen: false).showNamesFrom ==
        ShowNamesFrom.pfam;
    ShowInterproIdEnum showInterproIdAs =
        Provider.of<HSettings>(context, listen: false).showInterproIdAs;
    for (var i = 0; i < domainRows.length; i++) {
      if (!query) {
        final p3 = Offset(
          widthOffset,
          i * lineSpace * heightPerLine + startHeight,
        );
        final p4 = Offset(
          widthOffset,
          (i + 1) * (lineSpace) * heightPerLine + startHeight,
        );

        canvas.drawLine(
          p3,
          p4,
          paint
            ..color = Theme.of(context).colorScheme.onSurface
            ..strokeWidth = 2.0,
        );
      }
      for (var j = 0; j < domainRows[i].length; j++) {
        final domain = domains[domainRows[i][j]];
        final double start = domain.seqStart * pixelsPerResidue + widthOffset;
        final double end = domain.seqEnd * pixelsPerResidue + widthOffset;
        final double domainWidth = end - start;
        //
        _drawDomain(
          canvas,
          paint,
          Offset(start, i * lineSpace * heightPerLine + startHeight),
          domainWidth,
          heightPerLine,
          lastEnds[i],
          domain,
          textTheme,
          addPatterns,
          pfamNames,
          showInterproIdAs,
          size,
          query,
        );
        lastEnds[i] = end;
      }
    }
    for (int j = 0; j < lastEnds.length; j++) {
      if (lastEnds[j] <= endWidth && !query) {
        final p1 = Offset(
          lastEnds[j],
          (j + 0.5) * lineSpace * heightPerLine + startHeight,
        );
        final p2 = Offset(
          endWidth,
          (j + 0.5) * lineSpace * heightPerLine + startHeight,
        );
        canvas.drawLine(
          p1,
          p2,
          paint
            ..color = Theme.of(context).colorScheme.onSurface
            ..strokeWidth = 2.0,
        );

        final p3 = Offset(
          endWidth,
          j * lineSpace * heightPerLine + startHeight,
        );
        final p4 = Offset(
          endWidth,
          (j + 1) * lineSpace * heightPerLine + startHeight,
        );

        canvas.drawLine(
          p3,
          p4,
          paint
            ..color = Theme.of(context).colorScheme.onSurface
            ..strokeWidth = 2.0,
        );
      }
    }
  }

  void _drawDomain(
    Canvas canvas,
    Paint paint,
    Offset position,
    double width,
    double height,
    double lastEnd,
    Domain domain,
    TextTheme textTheme,
    bool addPatterns,
    bool pfamNames,
    ShowInterproIdEnum showInterproIdAs,
    Size size,
    bool query,
  ) {
    // set this up once in case we need it
    int featuresCount = 5;
    if (searchdata.getColors(domain.name).$3 != PatternType.horizontalLight) {
      featuresCount = (width / 10).round();
    }
    Pattern p1 = Pattern.fromValues(
      patternType: searchdata.getColors(domain.name).$3,
      fgColor: searchdata.getColors(domain.name).$5,
      bgColor: searchdata.getColors(domain.name).$4,
      featuresCount: featuresCount,
    );
    // First, the line preceeding the domain
    final double start = position.dx;
    final double startY = _rectTop(
      position.dy,
      0,
      heightPerLine,
    ); // adjust for spacing between rows
    if (start > lastEnd && !query) {
      final p1 = Offset(
        lastEnd,
        position.dy + (heightPerLine * (lineSpace / 2)),
      );
      final p2 = Offset(start, position.dy + (heightPerLine * (lineSpace / 2)));
      canvas.drawLine(
        p1,
        p2,
        paint
          ..color = Theme.of(context).colorScheme.onSurface
          ..strokeWidth = 2.0,
      );
    }
    if (width <= height) {
      // domain too small to draw pretty edges
      final theRect = Rect.fromLTWH(position.dx, startY, width, height);
      if (addPatterns) {
        p1.paintOnRect(canvas, size, theRect);
      } else {
        // solid fill
        canvas.drawRect(
          theRect,
          paint
            ..color =
                query
                    ? Theme.of(context).colorScheme.onSurface
                    : searchdata.getColors(domain.name).$1
            ..style = PaintingStyle.fill,
        );
      }
      // outline region either way
      canvas.drawRect(
        Rect.fromLTWH(position.dx, startY, width, height),
        paint
          ..color = Theme.of(context).colorScheme.onSurface
          ..style = PaintingStyle.stroke
          ..strokeWidth = 2.0,
      );
    } else {
      // Have enough room to draw the edges we want
      Path path = Path();
      // start at bottom left of domain
      path.moveTo(position.dx + height / 2, startY + height);
      if (domain.fullMatchStart) {
        // Round end to start
        Rect oval = Rect.fromLTWH(position.dx, startY, height, height);
        path.arcTo(oval, pi / 2, pi, false);
      } else {
        // jagged end
        path.lineTo(position.dx, startY + 5 * height / 6);
        path.lineTo(position.dx + height / 2, startY + 4 * height / 6);
        path.lineTo(position.dx, startY + 3 * height / 6);
        path.lineTo(position.dx + height / 2, startY + 2 * height / 6);
        path.lineTo(position.dx, startY + 1 * height / 6);
        path.lineTo(position.dx + height / 2, startY);
      }
      path.lineTo(
        position.dx + (width - (height / 2)),
        startY,
      ); // top edge of domain
      if (domain.fullMatchEnd) {
        // Round end
        Rect oval = Rect.fromLTWH(
          position.dx + width - (height),
          startY,
          height,
          height,
        );
        path.arcTo(oval, 3 * pi / 2, pi, false);
      } else {
        // jagged end
        path.lineTo(position.dx + width, startY + height / 6);
        path.lineTo(
          position.dx + (width - height / 2),
          startY + 2 * height / 6,
        );
        path.lineTo(position.dx + width, startY + 3 * height / 6);
        path.lineTo(
          position.dx + (width - height / 2),
          startY + 4 * height / 6,
        );
        path.lineTo(position.dx + width, startY + 5 * height / 6);
        path.lineTo(position.dx + (width - height / 2), startY + height);
      }
      path.lineTo(position.dx + height / 2, startY + height);
      if (addPatterns) {
        p1.paintOnPath(canvas, size, path);
      } else {
        canvas.drawPath(
          path,
          paint
            ..color =
                query
                    ? Theme.of(context).colorScheme.onSurface
                    : searchdata.getColors(domain.name).$1
            ..style = PaintingStyle.fill,
        );
      }
      // outline the domain either way
      canvas.drawPath(
        path,
        paint
          ..color = Theme.of(context).colorScheme.onSurface
          ..style = PaintingStyle.stroke
          ..strokeWidth = 2.0,
      );
    }
    // Now, add the name of the domain
    TextPainter painter;
    painter = TextPainter(
      textAlign: TextAlign.start,
      textDirection: TextDirection.ltr,
    );
    double textOffset = position.dx + (width / 2);

    Color textFG = searchdata.getColors(domain.name).$2;
    Color textBG = Color(0x00000000); // transparent
    if (addPatterns) {
      // text becomes white on black background for visibility
      textFG = Color(0xFFFFFFFF); // white
      textBG = Color(0xFF000000); // black
    }
    // see if all the data we'd like to display fits in the domain
    String name = domainLabel(domain, pfamNames, showInterproIdAs);
    painter.text =
        painter.text = TextSpan(
          text: name,
          style: textTheme.bodyMedium!.copyWith(
            color: query ? Theme.of(context).colorScheme.surface : textFG,
            backgroundColor:
                query ? Theme.of(context).colorScheme.onSurface : textBG,
          ),
        );
    painter.layout();
    if (painter.width <= (width - heightPerLine)) {
      // -2 to make sure domain extends past name
      Offset textPosition = Offset(textOffset - painter.width / 2, startY);
      painter.paint(canvas, textPosition);
    } else {
      //see if the domain name fits
      //  name = domain.source == AnnotationType.interpro && pfamNames && domain.pfamName != "" ? domain.pfamName : domain.name;
      var baseFontSize = textTheme.bodyMedium!.fontSize ?? 14.0;
      for (var size in [
        baseFontSize,
        baseFontSize * 0.9,
        baseFontSize * 0.8,
        baseFontSize * 0.7,
        baseFontSize * 0.6,
        baseFontSize * 0.5,
      ]) {
        painter.text = TextSpan(
          text: name,
          style: textTheme.bodyMedium!.copyWith(
            fontSize: size,
            color: query ? Theme.of(context).colorScheme.surface : textFG,
            backgroundColor:
                query ? Theme.of(context).colorScheme.onSurface : textBG,
          ),
        );
        painter.layout();
        if (painter.width <= (width - heightPerLine)) {
          Offset textPosition = Offset(
            textOffset - painter.width / 2,
            startY + (heightPerLine - painter.height) / 2,
          );
          painter.paint(canvas, textPosition);
          break;
        }
      }
    }
  }

  @override
  void paint(Canvas canvas, Size size) {
    // Draw domain structure of the sequence that the hit matched
    Paint paint = Paint()..style = PaintingStyle.fill;
    final legendStyle = textTheme.bodyMedium!.copyWith(
      color: colorScheme.onSurface,
    );
    TextPainter legendPainter = TextPainter(
      textAlign: TextAlign.start,
      textDirection: TextDirection.ltr,
      textHeightBehavior: _legendHeightBehavior,
    );
    legendPainter.text = TextSpan(
      text: _structureLegend(allDomains),
      style: legendStyle,
    );
    legendPainter.layout();
    legendPainter.paint(canvas, Offset(legendIndent, layout.structureTextTop));

    legendPainter.text = TextSpan(text: _queryLegend, style: legendStyle);
    legendPainter.layout();
    legendPainter.paint(canvas, Offset(legendIndent, layout.queryTextTop));
    // draw the structure/annotated domains
    _drawDomains(
      context,
      canvas,
      paint,
      domains,
      domainRows,
      layout.structureTop,
      textTheme,
      size,
      totalWidth,
      false,
      pixelsPerResidue,
    );
    // draw the queries

    // add the representation of the hit(s) to the sequence
    _drawDomains(
      context,
      canvas,
      paint,
      queries,
      queryRows,
      layout.queryTop,
      textTheme,
      size,
      totalWidth,
      true,
      pixelsPerResidue,
    );
  }

  @override
  bool shouldRepaint(covariant CustomPainter oldDelegate) => true;
}

bool abbreviationRequired(
  Hit hit,
  bool allDomains,
  bool showSequence,
  BuildContext context,
  double pixelsPerResidue,
) {
  bool pfamNames =
      Provider.of<HSettings>(context, listen: false).showNamesFrom ==
      ShowNamesFrom.pfam;
  ShowInterproIdEnum showInterproIdAs =
      Provider.of<HSettings>(context, listen: false).showInterproIdAs;
  //textWidth here is the width of the legend text
  TextPainter painter;
  painter = TextPainter(
    textAlign: TextAlign.start,
    textDirection: TextDirection.ltr,
  ); // find the height of a line using the same method we'll use when drawing.
  painter.text = TextSpan(
    text: "test",
    style: Theme.of(context).textTheme.bodyMedium,
  );
  painter.layout();
  double heightPerLine = painter.preferredLineHeight;
  for (var domain in hit.queries) {
    // figure out how long the domain needs to be to fit the text we'll put in it
    painter.text = TextSpan(
      text: domainLabel(domain, pfamNames, showInterproIdAs),
      style: Theme.of(context).textTheme.bodyMedium,
    );
    painter.layout();
    double domainWidth =
        painter.width +
        heightPerLine; // add heightperline to make room for rounded edges
    if (domainWidth / pixelsPerResidue >
        ((domain.seqEnd - domain.seqStart) + 1)) {
      // the text is too big to fit
      return true;
    }
  }
  // Now repeat for the sequence domains
  for (var domain in allDomains ? hit.domains : hit.structureDomains) {
    // figure out how long the domain needs to be to fit the text we'll put in it
    painter.text = TextSpan(
      text: domainLabel(domain, pfamNames, showInterproIdAs),
      style: Theme.of(context).textTheme.bodyMedium,
    );
    painter.layout();
    double domainWidth =
        painter.width +
        heightPerLine; // add heightperline to make room for rounded edges
    if (domainWidth / pixelsPerResidue >
        ((domain.seqEnd - domain.seqStart) + 1)) {
      // the text is too big to fit
      return true;
    }
  }
  if (showSequence) {
    // also consider the width needed to show the sequence
    String seqText = hit.sequence;
    painter.text = TextSpan(
      text: seqText,
      style: Theme.of(context).textTheme.bodyMedium,
    );
    painter.layout();
    double seqWidth = painter.width / hit.sequence.length;
    if (seqWidth > pixelsPerResidue) {
      return true;
    }
  }
  return false; // if we get here, the text fits without abbreviation
}

double requiredHitWidth(
  Hit hit,
  bool allDomains,
  bool showSequence,
  BuildContext context,
) {
  bool pfamNames =
      Provider.of<HSettings>(context, listen: false).showNamesFrom ==
      ShowNamesFrom.pfam;
  ShowInterproIdEnum showInterproIdAs =
      Provider.of<HSettings>(context, listen: false).showInterproIdAs;
  //textWidth here is the width of the legend text
  TextPainter painter;
  painter = TextPainter(
    textAlign: TextAlign.start,
    textDirection: TextDirection.ltr,
  ); // find the height of a line using the same method we'll use when drawing.
  painter.text = TextSpan(
    text: "test",
    style: Theme.of(context).textTheme.bodyMedium,
  );
  painter.layout();
  double heightPerLine = painter.preferredLineHeight;
  double widthPerChar = 0.0;
  for (var domain in hit.queries) {
    // figure out how long the domain needs to be to fit the text we'll put in it
    painter.text = TextSpan(
      text: domainLabel(domain, pfamNames, showInterproIdAs),
      style: Theme.of(context).textTheme.bodyMedium,
    );
    painter.layout();
    double domainWidth =
        painter.width +
        heightPerLine; // add heightperline to make room for rounded edges
    double domainWidthPerChar =
        domainWidth / ((domain.seqEnd - domain.seqStart) + 1);
    if (domainWidthPerChar > widthPerChar) {
      //this domain needs more room per character than previous ones
      widthPerChar = domainWidthPerChar;
    }
  }
  // Now repeat for the sequence domains
  for (var domain in allDomains ? hit.domains : hit.structureDomains) {
    // figure out how long the domain needs to be to fit the text we'll put in it
    painter.text = TextSpan(
      text: domainLabel(domain, pfamNames, showInterproIdAs),
      style: Theme.of(context).textTheme.bodyMedium,
    );
    painter.layout();
    double domainWidth =
        painter.width +
        heightPerLine; // add heightperline to make room for rounded edges
    double domainWidthPerChar =
        domainWidth / ((domain.seqEnd - domain.seqStart) + 1);
    if (domainWidthPerChar > widthPerChar) {
      //this domain needs more room per character than previous ones
      widthPerChar = domainWidthPerChar;
    }
  }
  if (showSequence) {
    // also consider the width needed to show the sequence
    String seqText = hit.sequence;
    painter.text = TextSpan(
      text: seqText,
      style: Theme.of(context).textTheme.bodyMedium,
    );
    painter.layout();
    double seqWidth = painter.width / hit.sequence.length;
    if (seqWidth > widthPerChar) {
      widthPerChar = seqWidth;
    }
  }
  return (widthPerChar * hit.seqLength) +
      _calcLegendDimensions(Theme.of(context).textTheme).$1;
}

//Widget to draw the data for a hit
class DrawHit extends StatefulWidget {
  const DrawHit({
    super.key,
    required this.hit,
    required this.searchdata,
    this.allDomains = false,
    this.fullWidth = true,
    this.showSequence = false,
    this.sequence = "",
    required this.maxLength,
    required this.pixelsPerResidue,
  });
  final Hit hit;
  final bool allDomains;
  final bool fullWidth;
  final SearchData searchdata;
  final bool showSequence;
  final String sequence;
  final int maxLength;
  final double pixelsPerResidue;
  @override
  State<DrawHit> createState() => _DrawHitState();
}

class _DrawHitState extends State<DrawHit> {
  final ScrollController _scrollController = ScrollController();

  @override
  void dispose() {
    _scrollController.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    //   print("Drawing hit: " + widget.hit.name+ "With  "+ widget.hit.queries.length.toString() + " queriy hits");
    final double width;
    double textWidth;
    (textWidth, _) = _calcLegendDimensions(Theme.of(context).textTheme);
    double widthPerChar =
        requiredHitWidth(
          widget.hit,
          widget.allDomains,
          widget.showSequence,
          context,
        ) /
        widget.hit.seqLength;
    if (widget.fullWidth) {
      double expandedPixelsPerResidue =
          widthPerChar > widget.pixelsPerResidue
              ? widthPerChar
              : widget.pixelsPerResidue;
      int expandedLength =
          widget.hit.seqLength > widget.maxLength
              ? widget.hit.seqLength
              : widget.maxLength;
      width = expandedLength * expandedPixelsPerResidue + textWidth;
      //  print("fullwidth for hit ${widget.hit.name} with expanded length $expandedLength and expanded pixels per residue $expandedPixelsPerResidue gives width $width");
      return Padding(
        padding: EdgeInsets.only(right: edgePad),
        child: Scrollbar(
          controller: _scrollController,
          thumbVisibility: true,
          scrollbarOrientation: ScrollbarOrientation.bottom,
          child: SingleChildScrollView(
            scrollDirection: Axis.horizontal,
            controller: _scrollController,
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                DrawDomains(
                  context: context,
                  sequence: widget.hit.sequence,
                  length: expandedLength,
                  domains:
                      widget.allDomains
                          ? widget.hit.domains
                          : widget.hit.structureDomains,
                  width: width,
                  queries: widget.hit.queries,
                  searchdata: widget.searchdata,
                  seqLength: widget.hit.seqLength,
                  seqEvalue: widget.hit.seqEvalue,
                  allDomains: widget.allDomains,
                  pixelsPerResidue: expandedPixelsPerResidue,
                ),
                if (widget.showSequence)
                  Padding(
                    padding: EdgeInsets.only(
                      left: textWidth,
                      right: legendIndent,
                    ),
                    child: Text(
                      style: Theme.of(context).textTheme.bodyMedium!.copyWith(
                        color: Theme.of(context).colorScheme.onSurface,
                      ),
                      widget.sequence,
                    ),
                  ),
              ],
            ),
          ),
        ),
      );
    } else {
      // make the hit fit in the window
      width =
          widget.hit.seqLength >= widget.maxLength
              ? MediaQuery.sizeOf(context).width - edgePad
              : widget.hit.seqLength * widget.pixelsPerResidue + textWidth;
      double adjustedPixelsPerResidue =
          widget.hit.seqLength > widget.maxLength
              ? widget.pixelsPerResidue *
                  (widget.maxLength.toDouble() /
                      widget.hit.seqLength.toDouble())
              : widget.pixelsPerResidue;
      return Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          DrawDomains(
            context: context,
            sequence: widget.hit.sequence,
            length: widget.maxLength,
            domains:
                widget.allDomains
                    ? widget.hit.domains
                    : widget.hit.structureDomains,
            width: width,
            queries: widget.hit.queries,
            searchdata: widget.searchdata,
            seqLength: widget.hit.seqLength,
            seqEvalue: widget.hit.seqEvalue,
            allDomains: widget.allDomains,
            pixelsPerResidue: adjustedPixelsPerResidue,
          ),
          if (widget.showSequence)
            Padding(
              padding: EdgeInsets.only(left: legendIndent),
              child: Text(
                "Sequence:",
                style: Theme.of(context).textTheme.bodyMedium!.copyWith(
                  color: Theme.of(context).colorScheme.onSurface,
                ),
              ),
            ),
          if (widget.showSequence)
            Padding(
              padding: EdgeInsets.symmetric(horizontal: legendIndent),
              child: Text(
                style: Theme.of(context).textTheme.bodyMedium!.copyWith(
                  color: Theme.of(context).colorScheme.onSurface,
                ),
                widget.sequence,
              ),
            ),
        ],
      );
    }
  }
}

// For a ListView of category cards keyed by ValueKey(signature): finds the
// card's current index, or null if its category is gone, so the list can move
// the card's state along with it.
int? categoryIndexForKey(List<SigCategory> categories, Key key) {
  if (key is! ValueKey<int>) return null;
  final int index = categories.indexWhere((c) => c.signature == key.value);
  return index >= 0 ? index : null;
}

// Widget to display the information for a category of hits
class DrawCategory extends StatefulWidget {
  const DrawCategory({
    super.key,
    required this.which,
    required this.from,
    required this.context,
    required this.maxLength,
    required this.pixelsPerResidue,
  });

  final int which;
  final SelectedBy from;
  final int maxLength;
  final double pixelsPerResidue;
  final BuildContext context;
  @override
  State<DrawCategory> createState() => _DrawCategory();
}

class _DrawCategory extends State<DrawCategory> {
  late bool fullWidth;
  @override
  void initState() {
    super.initState();
    fullWidth = false;
  }

  @override
  Widget build(BuildContext context) {
    return Consumer3<SearchData, HSettings, GraphData>(
      builder: (context, searchdata, hsettings, graphdata, child) {
        final SigCategory category =
            widget.from == SelectedBy.structure
                ? searchdata.rootHits[widget.which]
                : searchdata.currentHits[widget.which];
        final String hitText = category.hits.length == 1 ? "hit" : "hits";
        final Hit theHit = searchdata.hits[category.hits[0].toInt()];
        return Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Center(
              child: Text(
                style: Theme.of(context).textTheme.titleLarge!.copyWith(
                  color: Theme.of(context).colorScheme.onSurface,
                ),

                "${category.hits.length} $hitText with domain structure ${searchdata.structures[category.signature]}",
              ),
            ),
            Row(
              mainAxisAlignment: MainAxisAlignment.spaceBetween,
              children: [
                Column(
                  crossAxisAlignment: CrossAxisAlignment.start,
                  children: [
                    Padding(
                      padding: EdgeInsets.only(left: legendIndent),
                      child: Text(
                        overflow: TextOverflow.clip,
                        style: Theme.of(context).textTheme.bodyMedium!.copyWith(
                          color: Theme.of(context).colorScheme.onSurface,
                        ),
                        "Example: ${searchdata.hits[category.hits[0].toInt()].name}\nTaxon: ${graphdata.graph[searchdata.hits[category.hits[0].toInt()].taxid]!.name}\nDescription: ${searchdata.hits[category.hits[0].toInt()].description}",
                      ),
                    ),
                  ],
                ),
                Row(
                  children: [
                    (theHit.seqLength > widget.maxLength ||
                            abbreviationRequired(
                              theHit,
                              false,
                              false,
                              context,
                              widget.pixelsPerResidue,
                            ))
                        ? RotatedBox(
                          quarterTurns: 1,
                          child: IconButton.outlined(
                            iconSize: 24 * hsettings.scale,
                            onPressed: () {
                              setState(() {
                                fullWidth = !fullWidth;
                              });
                            },
                            icon:
                                fullWidth
                                    ? Icon(
                                      Icons.compress,
                                      color:
                                          Theme.of(
                                            context,
                                          ).colorScheme.onSurface,
                                    )
                                    : Icon(
                                      Icons.expand,
                                      color:
                                          Theme.of(
                                            context,
                                          ).colorScheme.onSurface,
                                    ),
                          ),
                        )
                        : SizedBox.shrink(),
                    IconButton.outlined(
                      iconSize: 24 * hsettings.scale,
                      onPressed: () {
                        searchdata.selectedStructure = widget.which;
                        searchdata.selectedBy = widget.from;
                        selectedEvalueScrollOffset = 0.0;
                        context.go("/subtreeevalue");
                      },
                      icon: Icon(
                        Icons.search,
                        color: Theme.of(context).colorScheme.onSurface,
                      ),
                    ),
                  ],
                ),
              ],
            ),

            DrawHit(
              hit: searchdata.hits[category.hits[0].toInt()],
              searchdata: searchdata,
              fullWidth: fullWidth,
              maxLength: widget.maxLength,
              pixelsPerResidue: widget.pixelsPerResidue,
            ),
          ],
        );
      },
    );
  }
}
