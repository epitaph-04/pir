#!/usr/bin/env python3
"""Generate batch_1a.jsonl — 50 NL→PolicyIR training examples."""
import json, os, sys

S = "You are a PolicyIR compiler. Convert the natural language policy to valid PolicyIR JSON. Write clean, minimal JSON."

def ex(pkg, policy, pir):
    return {"messages": [
        {"role": "system", "content": S},
        {"role": "user", "content": f"Package: {pkg}\n\nPolicy: {policy}"},
        {"role": "assistant", "content": json.dumps(pir, separators=(",", ":"))}
    ]}

DATA = [
    # ── Veterinary clinic appointment scheduling (5) ──────────
    ex("vet.appointment.emergency",
       "Allow emergency veterinary appointments when the case is marked as emergency priority and a valid pet ID exists in the system.",
       {"package":"vet.appointment.emergency","default":False,
        "rules":[{"when":[
            {"kind":"compare","field":"input.case.priority","op":"eq","value":"emergency"},
            {"kind":"exists","field":"input.pet.id"}
        ]}]}),

    ex("vet.appointment.booking",
       "Allow booking a veterinary appointment when the appointment type is wellness, vaccination, or surgery and the scheduled duration does not exceed 60 minutes.",
       {"package":"vet.appointment.booking","default":False,
        "rules":[{"when":[
            {"kind":"in","field":"input.appointment.type","values":["wellness","vaccination","surgery"]},
            {"kind":"compare","field":"input.appointment.duration_minutes","op":"lte","value":60}
        ]}]}),

    ex("vet.appointment.afterhours",
       "Allow after-hours veterinary appointments only when the on-call veterinarian is available and the case severity is critical or urgent.",
       {"package":"vet.appointment.afterhours","default":False,
        "rules":[{"when":[
            {"kind":"compare","field":"input.veterinarian.on_call","op":"eq","value":True},
            {"kind":"in","field":"input.case.severity","values":["critical","urgent"]}
        ]}]}),

    ex("vet.appointment.exotic",
       "Allow veterinary appointments for exotic pets when the species is not reptile, arachnid, or primate and a signed liability waiver exists on file.",
       {"package":"vet.appointment.exotic","default":False,
        "rules":[{"when":[
            {"kind":"not_in","field":"input.pet.species","values":["reptile","arachnid","primate"]},
            {"kind":"exists","field":"input.owner.liability_waiver"}
        ]}]}),

    ex("vet.appointment.followup",
       "Allow follow-up veterinary appointments when the original visit record exists, the number of days since the last visit is less than 30, and all prescribed medications have been picked up by the owner.",
       {"package":"vet.appointment.followup","default":False,
        "rules":[{"when":[
            {"kind":"exists","field":"input.original_visit.id"},
            {"kind":"compare","field":"input.original_visit.days_since","op":"lt","value":30},
            {"kind":"all","over":"input.prescriptions","as":"rx","where":[
                {"kind":"compare","field":"rx.picked_up","op":"eq","value":True}
            ]}
        ]}]}),

    # ── Renewable energy grid management (5) ──────────────────
    ex("energy.grid.solar",
       "Allow solar energy dispatch when the current solar array output is at least 500 kilowatts and the grid demand exceeds the current supply.",
       {"package":"energy.grid.solar","default":False,
        "rules":[{"when":[
            {"kind":"compare","field":"input.solar.output_kw","op":"gte","value":500},
            {"kind":"field_compare","left":"input.grid.demand_kw","op":"gt","right":"input.grid.supply_kw"}
        ]}]}),

    ex("energy.grid.battery",
       "Allow battery bank discharge when at least 3 battery units report charge level above 20 percent and the grid frequency has dropped below 50 hertz.",
       {"package":"energy.grid.battery","default":False,
        "rules":[{"when":[
            {"kind":"aggregate","agg":"count","over":"input.battery_units","filter":[
                {"kind":"compare","field":"charge_pct","op":"gt","value":20}
            ],"compare":"gte","value":3},
            {"kind":"compare","field":"input.grid.frequency_hz","op":"lt","value":50}
        ]}]}),

    ex("energy.grid.wind",
       "Allow wind turbine operation when wind speed is at least 5 meters per second and at most 25 meters per second and the turbine is not in maintenance mode.",
       {"package":"energy.grid.wind","default":False,
        "rules":[{"when":[
            {"kind":"compare","field":"input.wind.speed_ms","op":"gte","value":5},
            {"kind":"compare","field":"input.wind.speed_ms","op":"lte","value":25},
            {"kind":"not","condition":{"kind":"compare","field":"input.turbine.maintenance_mode","op":"eq","value":True}}
        ]}]}),

    ex("energy.grid.loadbalance",
       "Allow automatic load balancing when any grid node reports utilization above 85 percent and the total number of connected nodes is at least 10.",
       {"package":"energy.grid.loadbalance","default":False,
        "rules":[{"when":[
            {"kind":"any","over":"input.grid.nodes","as":"node","where":[
                {"kind":"compare","field":"node.utilization_pct","op":"gt","value":85}
            ]},
            {"kind":"aggregate","agg":"count","over":"input.grid.nodes","filter":[],"compare":"gte","value":10}
        ]}]}),

    ex("energy.grid.shutdown",
       "Allow emergency grid shutdown when the alert level is red or black and all circuit breakers are in ready state.",
       {"package":"energy.grid.shutdown","default":False,
        "rules":[{"when":[
            {"kind":"in","field":"input.alert.level","values":["red","black"]},
            {"kind":"all","over":"input.circuit_breakers","as":"breaker","where":[
                {"kind":"compare","field":"breaker.state","op":"eq","value":"ready"}
            ]}
        ]}]}),

    # ── Professional photography licensing (5) ────────────────
    ex("photo.license.commercial",
       "Allow commercial photography licensing when the intended usage is commercial and a signed model release form exists.",
       {"package":"photo.license.commercial","default":False,
        "rules":[{"when":[
            {"kind":"compare","field":"input.usage.type","op":"eq","value":"commercial"},
            {"kind":"exists","field":"input.documents.model_release"}
        ]}]}),

    ex("photo.license.editorial",
       "Allow editorial photography use when the shooting venue is not in the restricted list of white_house, pentagon, or classified_facility and the publication medium is newspaper, magazine, or online.",
       {"package":"photo.license.editorial","default":False,
        "rules":[{"when":[
            {"kind":"not_in","field":"input.venue.name","values":["white_house","pentagon","classified_facility"]},
            {"kind":"in","field":"input.publication.medium","values":["newspaper","magazine","online"]}
        ]}]}),

    ex("photo.license.drone",
       "Allow drone photography licensing when the operator has logged at least 50 flight hours, the planned altitude does not exceed 400 feet, and the airspace classification is G.",
       {"package":"photo.license.drone","default":False,
        "rules":[{"when":[
            {"kind":"compare","field":"input.operator.flight_hours","op":"gte","value":50},
            {"kind":"compare","field":"input.flight_plan.altitude_ft","op":"lte","value":400},
            {"kind":"compare","field":"input.airspace.classification","op":"eq","value":"G"}
        ]}]}),

    ex("photo.license.event",
       "Allow event photography licensing when the venue has a seating capacity of at least 100 and any of the required shooting permits have been approved.",
       {"package":"photo.license.event","default":False,
        "rules":[{"when":[
            {"kind":"nested","field":"input.venue","conditions":[
                {"kind":"compare","field":"seating_capacity","op":"gte","value":100}
            ]},
            {"kind":"any","over":"input.permits","as":"permit","where":[
                {"kind":"compare","field":"permit.status","op":"eq","value":"approved"}
            ]}
        ]}]}),

    ex("photo.license.stock",
       "Allow stock photography submission when all images in the batch contain complete EXIF metadata and the image resolution width exceeds the minimum accepted width.",
       {"package":"photo.license.stock","default":False,
        "rules":[{"when":[
            {"kind":"all","over":"input.images","as":"img","where":[
                {"kind":"exists","field":"img.exif_metadata"}
            ]},
            {"kind":"field_compare","left":"input.resolution.width_px","op":"gt","right":"input.limits.min_width_px"}
        ]}]}),

    # ── Craft beer quality control (5) ────────────────────────
    ex("beer.qc.gravity",
       "Allow batch release when the final gravity reading is less than the original gravity reading and the calculated alcohol by volume is between 3 and 12 percent.",
       {"package":"beer.qc.gravity","default":False,
        "rules":[{"when":[
            {"kind":"field_compare","left":"input.batch.final_gravity","op":"lt","right":"input.batch.original_gravity"},
            {"kind":"compare","field":"input.batch.abv_pct","op":"gte","value":3},
            {"kind":"compare","field":"input.batch.abv_pct","op":"lte","value":12}
        ]}]}),

    ex("beer.qc.ingredients",
       "Allow batch approval when all ingredients originate from certified suppliers and the preservative used is not in the banned additives list of sodium_benzoate, potassium_sorbate, or sulfite.",
       {"package":"beer.qc.ingredients","default":False,
        "rules":[{"when":[
            {"kind":"all","over":"input.batch.ingredients","as":"ing","where":[
                {"kind":"compare","field":"ing.supplier_certified","op":"eq","value":True}
            ]},
            {"kind":"not_in","field":"input.batch.preservative","values":["sodium_benzoate","potassium_sorbate","sulfite"]}
        ]}]}),

    ex("beer.qc.fermentation",
       "Allow fermentation to proceed when the tank temperature is at least 64 degrees Fahrenheit and at most 72 degrees Fahrenheit and at least 3 temperature sensors report readings within the target range.",
       {"package":"beer.qc.fermentation","default":False,
        "rules":[{"when":[
            {"kind":"compare","field":"input.tank.temp_f","op":"gte","value":64},
            {"kind":"compare","field":"input.tank.temp_f","op":"lte","value":72},
            {"kind":"aggregate","agg":"count","over":"input.tank.sensors","filter":[
                {"kind":"compare","field":"in_range","op":"eq","value":True}
            ],"compare":"gte","value":3}
        ]}]}),

    ex("beer.qc.contamination",
       "Deny a batch release when any sample in the quality panel shows bacterial colony count above the safety threshold of 100 CFU per milliliter.",
       {"package":"beer.qc.contamination","default":False,
        "rules":[{"when":[
            {"kind":"not","condition":{"kind":"any","over":"input.samples","as":"sample","where":[
                {"kind":"compare","field":"sample.colony_count_cfu","op":"gt","value":100}
            ]}}
        ]}],
        "deny":[{"when":[
            {"kind":"any","over":"input.samples","as":"sample","where":[
                {"kind":"compare","field":"sample.colony_count_cfu","op":"gt","value":100}
            ]}
        ],"msg":"Batch contamination detected: sample colony count exceeds 100 CFU/mL threshold"}]}),

    ex("beer.qc.labeling",
       "Allow label approval when a valid batch number exists, the beer style is one of IPA, stout, lager, wheat, or sour, and the brewer name is present on the label.",
       {"package":"beer.qc.labeling","default":False,
        "rules":[{"when":[
            {"kind":"exists","field":"input.label.batch_number"},
            {"kind":"in","field":"input.label.style","values":["IPA","stout","lager","wheat","sour"]},
            {"kind":"exists","field":"input.label.brewer_name"}
        ]}]}),

    # ── Mountain rescue team dispatch (5) ─────────────────────
    ex("rescue.dispatch.avalanche",
       "Allow avalanche rescue team dispatch when the assessed risk level is high or extreme and at least 6 qualified team members are available for deployment.",
       {"package":"rescue.dispatch.avalanche","default":False,
        "rules":[{"when":[
            {"kind":"in","field":"input.assessment.risk_level","values":["high","extreme"]},
            {"kind":"aggregate","agg":"count","over":"input.team.members","filter":[
                {"kind":"compare","field":"available","op":"eq","value":True}
            ],"compare":"gte","value":6}
        ]}]}),

    ex("rescue.dispatch.helicopter",
       "Allow helicopter dispatch for mountain rescue when the weather status is not grounded and the rescue site altitude exceeds the treeline altitude limit.",
       {"package":"rescue.dispatch.helicopter","default":False,
        "rules":[{"when":[
            {"kind":"not","condition":{"kind":"compare","field":"input.weather.status","op":"eq","value":"grounded"}},
            {"kind":"field_compare","left":"input.rescue_site.altitude_m","op":"gt","right":"input.region.treeline_altitude_m"}
        ]}]}),

    ex("rescue.dispatch.night",
       "Allow night rescue operations when ground visibility is at least 100 meters and all dispatched team members hold valid night-operations certification.",
       {"package":"rescue.dispatch.night","default":False,
        "rules":[{"when":[
            {"kind":"compare","field":"input.conditions.visibility_m","op":"gte","value":100},
            {"kind":"all","over":"input.team.members","as":"member","where":[
                {"kind":"compare","field":"member.night_certified","op":"eq","value":True}
            ]}
        ]}]}),

    ex("rescue.dispatch.medical",
       "Allow medical evacuation dispatch when the reported injury type is fracture, hypothermia, or cardiac_arrest, GPS coordinates for the patient location exist, and the patient record includes name and age.",
       {"package":"rescue.dispatch.medical","default":False,
        "rules":[{"when":[
            {"kind":"in","field":"input.injury.type","values":["fracture","hypothermia","cardiac_arrest"]},
            {"kind":"exists","field":"input.location.gps_coordinates"},
            {"kind":"nested","field":"input.patient","conditions":[
                {"kind":"exists","field":"name"},
                {"kind":"exists","field":"age"}
            ]}
        ]}]}),

    ex("rescue.dispatch.zone",
       "Allow rescue team dispatch when any reported condition at the incident site is classified as life-threatening and the operational zone is not in restricted military areas of zone_alpha, zone_bravo, or zone_charlie.",
       {"package":"rescue.dispatch.zone","default":False,
        "rules":[{"when":[
            {"kind":"any","over":"input.incident.conditions","as":"cond","where":[
                {"kind":"compare","field":"cond.classification","op":"eq","value":"life_threatening"}
            ]},
            {"kind":"not_in","field":"input.zone.id","values":["zone_alpha","zone_bravo","zone_charlie"]}
        ]}]}),

    # ── Heritage building renovation permits (5) ──────────────
    ex("heritage.permit.structural",
       "Allow structural renovation of a heritage building when the listing grade is Grade_I or Grade_II and the proposed materials do not include prohibited items such as vinyl, aluminum_siding, or uPVC.",
       {"package":"heritage.permit.structural","default":False,
        "rules":[{"when":[
            {"kind":"in","field":"input.building.listing_grade","values":["Grade_I","Grade_II"]},
            {"kind":"not_in","field":"input.proposal.primary_material","values":["vinyl","aluminum_siding","uPVC"]}
        ]}]}),

    ex("heritage.permit.facade",
       "Allow facade restoration when all proposed replacement materials match the original building specification and a completed structural survey report exists.",
       {"package":"heritage.permit.facade","default":False,
        "rules":[{"when":[
            {"kind":"all","over":"input.proposal.materials","as":"mat","where":[
                {"kind":"compare","field":"mat.matches_original","op":"eq","value":True}
            ]},
            {"kind":"exists","field":"input.documents.survey_report"}
        ]}]}),

    ex("heritage.permit.interior",
       "Allow interior heritage renovation when the type of work is plumbing, electrical, or decorative and the estimated project cost does not exceed 500000 pounds.",
       {"package":"heritage.permit.interior","default":False,
        "rules":[{"when":[
            {"kind":"in","field":"input.work.type","values":["plumbing","electrical","decorative"]},
            {"kind":"compare","field":"input.budget.estimated_cost","op":"lte","value":500000}
        ]}]}),

    ex("heritage.permit.emergency_repair",
       "Allow emergency heritage repair without full committee review when a structural engineer report is on file and the assessed damage severity score exceeds the safety intervention threshold.",
       {"package":"heritage.permit.emergency_repair","default":False,
        "rules":[{"when":[
            {"kind":"exists","field":"input.documents.engineer_report"},
            {"kind":"field_compare","left":"input.damage.severity_score","op":"gt","right":"input.thresholds.safety_intervention"}
        ]}]}),

    ex("heritage.permit.landscape",
       "Allow landscape modification on a heritage site when no protected feature is found among the site features and the proposed modification area does not exceed 200 square meters.",
       {"package":"heritage.permit.landscape","default":False,
        "rules":[{"when":[
            {"kind":"not","condition":{"kind":"any","over":"input.site.features","as":"feat","where":[
                {"kind":"compare","field":"feat.protected","op":"eq","value":True}
            ]}},
            {"kind":"compare","field":"input.proposal.area_sqm","op":"lte","value":200}
        ]}]}),

    # ── Competitive swimming meet rules (5) ───────────────────
    ex("swim.meet.entry",
       "Allow swimmer entry when the swimmer's age is at least 8 and at most 18 and the registered stroke is freestyle, backstroke, butterfly, or breaststroke.",
       {"package":"swim.meet.entry","default":False,
        "rules":[{"when":[
            {"kind":"compare","field":"input.swimmer.age","op":"gte","value":8},
            {"kind":"compare","field":"input.swimmer.age","op":"lte","value":18},
            {"kind":"in","field":"input.event.stroke","values":["freestyle","backstroke","butterfly","breaststroke"]}
        ]}]}),

    ex("swim.meet.relay",
       "Allow relay team entry when all four team members have a recorded qualifying time and the team roster contains exactly 4 swimmers.",
       {"package":"swim.meet.relay","default":False,
        "rules":[{"when":[
            {"kind":"all","over":"input.team.members","as":"swimmer","where":[
                {"kind":"exists","field":"swimmer.qualifying_time"}
            ]},
            {"kind":"aggregate","agg":"count","over":"input.team.members","filter":[],"compare":"eq","value":4}
        ]}]}),

    ex("swim.meet.record",
       "Allow a new meet record to be recognized when the swimmer's finishing time is less than the current meet record time and electronic timing confirmation data exists.",
       {"package":"swim.meet.record","default":False,
        "rules":[{"when":[
            {"kind":"field_compare","left":"input.result.time_ms","op":"lt","right":"input.records.current_meet_record_ms"},
            {"kind":"exists","field":"input.timing.electronic_confirmation"}
        ]}]}),

    ex("swim.meet.disqualification",
       "Deny a swim result and disqualify the swimmer when any stroke violation is recorded during the race or a false start infraction is flagged by the starter.",
       {"package":"swim.meet.disqualification","default":False,
        "rules":[{"when":[
            {"kind":"not","condition":{"kind":"any","over":"input.race.infractions","as":"infraction","where":[
                {"kind":"in","field":"infraction.type","values":["stroke_violation","false_start"]}
            ]}}
        ]}],
        "deny":[{"when":[
            {"kind":"any","over":"input.race.infractions","as":"infraction","where":[
                {"kind":"in","field":"infraction.type","values":["stroke_violation","false_start"]}
            ]}
        ],"msg":"Swimmer disqualified: {input.race.infractions} recorded during event {input.event.name}"}]}),

    ex("swim.meet.qualifying",
       "Allow a swimmer to advance to finals when their personal best time is faster than the qualifying standard time and the swimmer is not currently suspended from competition.",
       {"package":"swim.meet.qualifying","default":False,
        "rules":[{"when":[
            {"kind":"field_compare","left":"input.swimmer.personal_best_ms","op":"lt","right":"input.event.qualifying_standard_ms"},
            {"kind":"not","condition":{"kind":"compare","field":"input.swimmer.suspended","op":"eq","value":True}}
        ]}]}),

    # ── Organic farm certification (5) ────────────────────────
    ex("organic.cert.soil",
       "Allow organic soil certification when all soil test samples show pesticide residue below the maximum allowable threshold and the farm has been free of synthetic chemicals for at least 3 years.",
       {"package":"organic.cert.soil","default":False,
        "rules":[{"when":[
            {"kind":"all","over":"input.soil_tests","as":"test","where":[
                {"kind":"compare","field":"test.pesticide_residue_ppm","op":"lt","value":0.01}
            ]},
            {"kind":"compare","field":"input.farm.years_chemical_free","op":"gte","value":3}
        ]}]}),

    ex("organic.cert.pesticide",
       "Allow crop certification when the primary pest control method is not in the banned substance list of glyphosate, atrazine, or chlorpyrifos and the field inspection score is at least 85 out of 100.",
       {"package":"organic.cert.pesticide","default":False,
        "rules":[{"when":[
            {"kind":"not_in","field":"input.farm.pest_control_method","values":["glyphosate","atrazine","chlorpyrifos"]},
            {"kind":"compare","field":"input.inspection.score","op":"gte","value":85}
        ]}]}),

    ex("organic.cert.livestock",
       "Allow organic livestock certification when the farm provides at least 2 acres of pasture per animal and all animals have been fed exclusively certified organic feed.",
       {"package":"organic.cert.livestock","default":False,
        "rules":[{"when":[
            {"kind":"compare","field":"input.farm.acres_per_animal","op":"gte","value":2},
            {"kind":"all","over":"input.livestock","as":"animal","where":[
                {"kind":"compare","field":"animal.organic_feed_only","op":"eq","value":True}
            ]}
        ]}]}),

    ex("organic.cert.labeling",
       "Allow use of the organic certification label when a valid certification number exists on record and the product category is one of produce, dairy, or grain.",
       {"package":"organic.cert.labeling","default":False,
        "rules":[{"when":[
            {"kind":"exists","field":"input.certification.number"},
            {"kind":"in","field":"input.product.category","values":["produce","dairy","grain"]}
        ]}]}),

    ex("organic.cert.transition",
       "Allow transitional organic status when the farm has been chemical-free for at least 1 year but less than 3 years and the farm is not currently under regulatory investigation.",
       {"package":"organic.cert.transition","default":False,
        "rules":[{"when":[
            {"kind":"compare","field":"input.farm.years_chemical_free","op":"gte","value":1},
            {"kind":"compare","field":"input.farm.years_chemical_free","op":"lt","value":3},
            {"kind":"not","condition":{"kind":"compare","field":"input.farm.under_investigation","op":"eq","value":True}}
        ]}]}),

    # ── Planetarium show scheduling (5) ───────────────────────
    ex("planetarium.schedule.booking",
       "Allow planetarium show booking when the requested audience size does not exceed the dome capacity of 250 seats and the show format is fulldome, laser, or live_narration.",
       {"package":"planetarium.schedule.booking","default":False,
        "rules":[{"when":[
            {"kind":"compare","field":"input.booking.audience_size","op":"lte","value":250},
            {"kind":"in","field":"input.show.format","values":["fulldome","laser","live_narration"]}
        ]}]}),

    ex("planetarium.schedule.maintenance",
       "Allow scheduling a planetarium show on a given day when the day is not a scheduled maintenance day and the requested show start time is before the facility closing time.",
       {"package":"planetarium.schedule.maintenance","default":False,
        "rules":[{"when":[
            {"kind":"not","condition":{"kind":"compare","field":"input.day.is_maintenance","op":"eq","value":True}},
            {"kind":"field_compare","left":"input.show.start_time","op":"lt","right":"input.facility.closing_time"}
        ]}]}),

    ex("planetarium.schedule.education",
       "Allow educational show scheduling when all content modules in the program have been reviewed and approved by the science advisory team and the target student grade level is between 3 and 12.",
       {"package":"planetarium.schedule.education","default":False,
        "rules":[{"when":[
            {"kind":"all","over":"input.program.modules","as":"mod","where":[
                {"kind":"compare","field":"mod.reviewed","op":"eq","value":True}
            ]},
            {"kind":"compare","field":"input.audience.grade_level","op":"gte","value":3},
            {"kind":"compare","field":"input.audience.grade_level","op":"lte","value":12}
        ]}]}),

    ex("planetarium.schedule.special",
       "Allow a special event booking when no scheduling conflict exists for the requested time slot, at least 2 staff members are assigned to the event, and a booking deposit has been received.",
       {"package":"planetarium.schedule.special","default":False,
        "rules":[{"when":[
            {"kind":"not","condition":{"kind":"any","over":"input.schedule.slots","as":"slot","where":[
                {"kind":"compare","field":"slot.conflict","op":"eq","value":True}
            ]}},
            {"kind":"aggregate","agg":"count","over":"input.event.staff","filter":[
                {"kind":"compare","field":"assigned","op":"eq","value":True}
            ],"compare":"gte","value":2},
            {"kind":"exists","field":"input.event.booking_deposit"}
        ]}]}),

    ex("planetarium.schedule.rating",
       "Allow a planetarium show to be listed for public audiences when the content age rating is general, educational, or family and the primary content theme is not in the restricted list of horror, violence, or occult.",
       {"package":"planetarium.schedule.rating","default":False,
        "rules":[{"when":[
            {"kind":"in","field":"input.show.age_rating","values":["general","educational","family"]},
            {"kind":"not_in","field":"input.show.primary_theme","values":["horror","violence","occult"]}
        ]}]}),

    # ── Theater production licensing (5) ──────────────────────
    ex("theater.license.performance",
       "Allow theater performance licensing when the venue seating capacity is at least 50 and a valid fire safety certificate is on file for the venue.",
       {"package":"theater.license.performance","default":False,
        "rules":[{"when":[
            {"kind":"compare","field":"input.venue.seating_capacity","op":"gte","value":50},
            {"kind":"exists","field":"input.venue.fire_safety_certificate"}
        ]}]}),

    ex("theater.license.musical",
       "Allow musical production licensing when all songs in the production have cleared performance rights and the production category is not in the restricted list of parody_unauthorized or adaptation_unauthorized.",
       {"package":"theater.license.musical","default":False,
        "rules":[{"when":[
            {"kind":"all","over":"input.production.songs","as":"song","where":[
                {"kind":"compare","field":"song.rights_cleared","op":"eq","value":True}
            ]},
            {"kind":"not_in","field":"input.production.category","values":["parody_unauthorized","adaptation_unauthorized"]}
        ]}]}),

    ex("theater.license.pyrotechnics",
       "Allow stage pyrotechnics use when at least 2 certified safety crew members are on duty, the venue has an operational sprinkler system, and the planned effect type is spark, flash, or smoke.",
       {"package":"theater.license.pyrotechnics","default":False,
        "rules":[{"when":[
            {"kind":"aggregate","agg":"count","over":"input.crew.safety_members","filter":[
                {"kind":"compare","field":"certified","op":"eq","value":True}
            ],"compare":"gte","value":2},
            {"kind":"nested","field":"input.venue","conditions":[
                {"kind":"compare","field":"has_sprinkler","op":"eq","value":True}
            ]},
            {"kind":"in","field":"input.effect.type","values":["spark","flash","smoke"]}
        ]}]}),

    ex("theater.license.outdoor",
       "Allow outdoor theater performance when the projected noise level does not exceed the local ordinance limit, the scheduled performance end time is before the municipal curfew time, and any required community permits have been granted.",
       {"package":"theater.license.outdoor","default":False,
        "rules":[{"when":[
            {"kind":"field_compare","left":"input.performance.noise_db","op":"lte","right":"input.ordinance.max_noise_db"},
            {"kind":"field_compare","left":"input.performance.end_time","op":"lt","right":"input.ordinance.curfew_time"},
            {"kind":"any","over":"input.permits","as":"permit","where":[
                {"kind":"compare","field":"permit.status","op":"eq","value":"granted"}
            ]}
        ]}]}),

    ex("theater.license.broadcast",
       "Allow live broadcast of a theater production when broadcast rights documentation exists on file, the production is not under an exclusivity agreement, and the broadcast platform is streaming, television, or radio.",
       {"package":"theater.license.broadcast","default":False,
        "rules":[{"when":[
            {"kind":"exists","field":"input.documents.broadcast_rights"},
            {"kind":"not","condition":{"kind":"compare","field":"input.production.exclusivity_agreement","op":"eq","value":True}},
            {"kind":"in","field":"input.broadcast.platform","values":["streaming","television","radio"]}
        ]}]}),
]

# ── Write ─────────────────────────────────────────────────────
os.makedirs("pir/training/data", exist_ok=True)
out = "pir/training/data/batch_1a.jsonl"
with open(out, "w") as f:
    for row in DATA:
        f.write(json.dumps(row, ensure_ascii=False) + "\n")
print(f"Wrote {len(DATA)} examples → {out}")

# ── Validate ──────────────────────────────────────────────────
def check_conditions(conds, path=""):
    for i, c in enumerate(conds):
        loc = f"{path}[{i}]"
        assert isinstance(c, dict), f"{loc}: condition is not a dict"
        assert "kind" in c, f"{loc}: missing 'kind' — got keys {list(c.keys())}"
        k = c["kind"]
        if k == "not":
            check_conditions([c["condition"]], f"{loc}.not")
        elif k in ("any", "all"):
            check_conditions(c["where"], f"{loc}.{k}")
        elif k == "aggregate" and "filter" in c:
            check_conditions(c["filter"], f"{loc}.aggregate")
        elif k == "nested":
            check_conditions(c["conditions"], f"{loc}.nested")

passed, failed = 0, 0
with open(out) as f:
    for lineno, line in enumerate(f, 1):
        try:
            obj = json.loads(line)
            assert len(obj["messages"]) == 3, "need 3 messages"
            pir = json.loads(obj["messages"][2]["content"])
            assert "package" in pir, "missing package"
            assert "default" in pir, "missing default"
            assert "rules" in pir, "missing rules"
            assert isinstance(pir["rules"], list), "rules not list"
            for rule in pir["rules"]:
                check_conditions(rule.get("when", []), f"rules")
            for rule in pir.get("deny", []):
                assert "msg" in rule, "deny rule missing msg"
                check_conditions(rule.get("when", []), f"deny")
            passed += 1
        except Exception as e:
            failed += 1
            print(f"  FAIL line {lineno}: {e}")

print(f"\nSelf-validation: {passed}/{passed+failed} passed, {failed} failed")
if failed:
    sys.exit(1)
